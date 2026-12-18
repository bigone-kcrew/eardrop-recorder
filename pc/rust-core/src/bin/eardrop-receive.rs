//! Explicit local provisioning/receiver utility. Never writes bearer tokens to the console.
use eardrop_compat::lan_receiver::PairingStore;
use std::{
    env,
    io::{self, BufRead},
    net::SocketAddrV4,
    path::Path,
};

const USAGE: &str = "사용법: eardrop-receive init <새 전용 폴더> <PC IPv4> | fingerprint <폴더> | pair <폴더> <새 pair-이름.json> | devices <폴더> | revoke <폴더> <기기 ID> | listen <폴더> <PC IPv4:포트>";
fn run(args: &[std::ffi::OsString]) -> io::Result<()> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidInput, USAGE);
    let Some(action) = args.first().and_then(|v| v.to_str()) else {
        return Err(invalid());
    };
    match (action, args) {
        ("init", [_, root, address]) => {
            let ip = address
                .to_str()
                .ok_or_else(invalid)?
                .parse()
                .map_err(|_| invalid())?;
            let store = PairingStore::initialize(Path::new(root), ip)?;
            println!("인증서 SHA-256 지문  {}", store.fingerprint());
        }
        ("fingerprint", [_, root]) => {
            let store = PairingStore::open(Path::new(root))?;
            println!("{}", store.fingerprint());
        }
        ("pair", [_, root, destination]) => {
            PairingStore::open(Path::new(root))?.pair_to_file(Path::new(destination))?;
            println!("새 개인 페어링 파일에 기기 설정을 저장했습니다.");
        }
        ("devices", [_, root]) => {
            let store = PairingStore::open(Path::new(root))?;
            println!("{}", serde_json::to_string(&store.registered_devices()?)?);
        }
        ("revoke", [_, root, device]) => {
            let device = device.to_str().ok_or_else(invalid)?;
            PairingStore::open(Path::new(root))?.revoke_device(device)?;
            println!("기기 토큰을 폐기했습니다.");
        }
        ("listen", [_, root, address]) => {
            let bind: SocketAddrV4 = address
                .to_str()
                .ok_or_else(invalid)?
                .parse()
                .map_err(|_| invalid())?;
            let store = PairingStore::open(Path::new(root))?;
            let pin = store.fingerprint().to_owned();
            let server = store.listen(bind)?;
            println!("HTTPS 수신 주소  https://{}\n인증서 SHA-256 지문  {}\n종료하려면 Enter를 누르세요.", server.address, pin);
            io::stdin().lock().read_line(&mut String::new())?;
            server.shutdown();
        }
        _ => return Err(invalid()),
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    match run(&env::args_os().skip(1).collect::<Vec<_>>()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            if error.kind() == io::ErrorKind::InvalidInput {
                eprintln!("{USAGE}");
            } else {
                eprintln!("작업을 완료하지 못했습니다 ({:?}).", error.kind());
            }
            std::process::ExitCode::FAILURE
        }
    }
}
