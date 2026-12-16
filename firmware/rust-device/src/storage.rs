//! SD-MMC storage for the recorder. Mount failures never format the card.
use esp_idf_svc::{
    fs::fatfs::Fatfs,
    hal::{gpio::{AnyIOPin, Gpio39, Gpio40, Gpio41}, sd::{mmc::{SdMmcHostDriver, SDMMC1}, SdCardDriver}},
    io::vfs::MountedFatfs,
    sys::EspError,
};
use std::{fs::{self, File, OpenOptions}, io::{self, Read, Seek, SeekFrom, Write}, path::PathBuf};

pub(super) const MOUNT_PATH: &str = "/sdcard";
const READ_LIMIT: usize = 1024 * 1024;
const CHUNK_LIMIT: usize = 64 * 1024;
type Card = SdCardDriver<SdMmcHostDriver<'static>>;
type MountedCard = MountedFatfs<Fatfs<Card>>;

#[derive(Debug)]
#[allow(dead_code)]
pub enum StorageError {
    Device(EspError),
    File(io::Error),
    Mount(&'static str, Box<StorageError>),
    InvalidName,
    TooLarge,
}
impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Device(error) => write!(f, "{error}"),
            Self::File(error) => write!(f, "{error}"),
            Self::Mount(step, error) => write!(f, "{step}: {error}"),
            Self::InvalidName => f.write_str("invalid filename"),
            Self::TooLarge => f.write_str("file exceeds read limit"),
        }
    }
}
impl std::error::Error for StorageError {}

fn mount_step<T, E: Into<StorageError>>(result: Result<T, E>, step: &'static str) -> Result<T, StorageError> {
    result.map_err(|error| StorageError::Mount(step, Box::new(error.into())))
}
impl From<EspError> for StorageError { fn from(e: EspError) -> Self { Self::Device(e) } }
impl From<io::Error> for StorageError { fn from(e: io::Error) -> Self { Self::File(e) } }

/// Single owner of the mount and any operation on it.
#[allow(dead_code)]
pub struct Storage { _mounted: MountedCard }

#[allow(dead_code)]
impl Storage {
    /// Requires exclusive access and no active file handles on drive zero.
    pub fn format_card(&mut self) -> Result<(), StorageError> {
        use esp_idf_svc::sys::{self, FM_FAT32, FRESULT_FR_OK, MKFS_PARM};
        let options = MKFS_PARM {
            fmt: FM_FAT32 as _,
            n_fat: 2,
            ..Default::default()
        };
        let mut work = vec![0u8; 4096];
        // Drive zero is the SD card registered by mount().
        let unmounted = unsafe { sys::f_mount(std::ptr::null_mut(), c"0:".as_ptr(), 0) };
        if unmounted != FRESULT_FR_OK {
            return Err(io::Error::other(format!("SD unmount error {unmounted}")).into());
        }
        let result = unsafe {
            sys::f_mkfs(c"0:".as_ptr(), &options, work.as_mut_ptr().cast(), work.len() as _)
        };
        if result != FRESULT_FR_OK {
            return Err(io::Error::other(format!("FAT32 format error {result}")).into());
        }
        Ok(())
    }

    /// Mount the card in one-bit mode and verify that the FAT root is readable.
    pub fn mount(slot: SDMMC1<'static>, clk:Gpio39<'static>, cmd:Gpio41<'static>, data:Gpio40<'static>) -> Result<Self, StorageError> {
        // Existing SD_MMC.setPins(clk=39, cmd=41, d0=40); 1-bit mode.
        let host = mount_step(SdMmcHostDriver::new_1bit(
            slot, cmd, clk, data,
            AnyIOPin::none(), AnyIOPin::none(), &Default::default(),
        ), "initialize SD host")?;
        let card = mount_step(SdCardDriver::new_mmc(host, &Default::default()), "initialize SD card")?;
        let fat = mount_step(Fatfs::new_sdcard(0, card), "register FAT drive")?;
        // No format-on-failure path exists here.
        let mounted = mount_step(MountedFatfs::mount(fat, MOUNT_PATH, 10), "register FAT filesystem")?;
        // esp-idf-svc 0.54.0 does not check f_mount's return value; force
        // filesystem access and reject the mount if the root cannot be opened.
        drop(mount_step(fs::read_dir(MOUNT_PATH), "open FAT root")?);
        Ok(Self { _mounted: mounted })
    }

    fn path(name: &str) -> Result<PathBuf, StorageError> {
        if !eardrop_firmware_core::storage_name::valid_recording_name(name)
            && !eardrop_firmware_core::storage_name::valid_recording_path(name) {
            return Err(StorageError::InvalidName);
        }
        Ok(PathBuf::from(MOUNT_PATH).join(name))
    }

    pub fn read_small(&mut self, name: &str) -> Result<Vec<u8>, StorageError> {
        let file = File::open(Self::path(name)?)?;
        let mut bytes = Vec::new();
        file.take((READ_LIMIT + 1) as u64).read_to_end(&mut bytes)?;
        if bytes.len() > READ_LIMIT { return Err(StorageError::TooLarge); }
        Ok(bytes)
    }

    /// Read a bounded portion of an existing recording without loading it all.
    pub fn read_chunk(&mut self, name: &str, offset: u64, out: &mut [u8]) -> Result<usize, StorageError> {
        if out.len() > CHUNK_LIMIT { return Err(StorageError::TooLarge); }
        let mut file = File::open(Self::path(name)?)?;
        file.seek(SeekFrom::Start(offset))?;
        Ok(file.read(out)?)
    }

    /// Query available bytes on the mounted SD card once before capture.
    pub fn prepare_unsynced(&mut self) -> Result<(), StorageError> {
        fs::create_dir_all(PathBuf::from(MOUNT_PATH).join("rec/unsynced"))?;
        Ok(())
    }

    pub fn base_available(&self, base: &str) -> Result<bool,StorageError> {
        for ext in ["wav","json","sent","conflict","sha","json.tmp"] {
            if Self::path(&format!("{base}.{ext}"))?.try_exists()? {return Ok(false);}
        }
        Ok(true)
    }

    pub fn open_wav(&self, name: &str) -> Result<File, StorageError> {
        if !name.ends_with(".wav") || !eardrop_firmware_core::storage_name::valid_recording_path(name) {
            return Err(StorageError::InvalidName);
        }
        Ok(File::open(Self::path(name)?)?)
    }

    pub fn free_bytes(&self) -> Result<u64, StorageError> {
        let mut total = 0;
        let mut free = 0;
        // SAFETY: constant NUL-terminated mount path and two live out-pointers.
        esp_idf_svc::sys::esp!(unsafe {
            esp_idf_svc::sys::esp_vfs_fat_info(c"/sdcard".as_ptr(), &mut total, &mut free)
        })?;
        Ok(free)
    }

    pub fn create_recording(&mut self, name: &str) -> Result<File, StorageError> {
        if !name.ends_with(".wav") || !eardrop_firmware_core::storage_name::valid_recording_path(name) {
            return Err(StorageError::InvalidName);
        }
        Ok(OpenOptions::new().write(true).create_new(true).open(Self::path(name)?)?)
    }

    /// Create the initial settings file without replacing an existing one.
    pub fn create_config(&mut self, data: &[u8]) -> Result<(), StorageError> {
        let path = Self::path("config.json")?;
        let mut file = OpenOptions::new().write(true).create_new(true).open(&path)?;
        if let Err(error) = file.write_all(data).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = fs::remove_file(path);
            return Err(error.into());
        }
        Ok(())
    }

    /// Create only a new file in an existing directory. Never overwrite a recording.
    /// Failure can leave a partial new file; this prototype does not delete it.
    pub fn write_new(&mut self, name: &str, data: &[u8]) -> Result<(), StorageError> {
        let mut file = OpenOptions::new().write(true).create_new(true).open(Self::path(name)?)?;
        file.write_all(data)?;
        file.sync_all()?;
        Ok(())
    }
}
