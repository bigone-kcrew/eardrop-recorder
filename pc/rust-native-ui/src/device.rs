use std::{fmt, str::FromStr};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Device {
    #[default]
    Cpu,
    Cuda(u32),
    Vulkan(u32),
}

impl FromStr for Device {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value == "cpu" {
            return Ok(Self::Cpu);
        }
        let error = "장치를 cpu, cuda:N, vulkan:N 중 하나로 지정해 주세요.";
        let (backend, index) = value.split_once(':').ok_or(error)?;
        if !index.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(error);
        }
        let index = index.parse().map_err(|_| error)?;
        match backend {
            "cuda" => Ok(Self::Cuda(index)),
            "vulkan" => Ok(Self::Vulkan(index)),
            _ => Err(error),
        }
    }
}

impl fmt::Display for Device {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.gpu() {
            Some((backend, index)) => write!(output, "{backend}:{index}"),
            None => output.write_str("cpu"),
        }
    }
}

impl Device {
    pub(crate) fn gpu(self) -> Option<(&'static str, u32)> {
        match self {
            Self::Cpu => None,
            Self::Cuda(index) => Some(("cuda", index)),
            Self::Vulkan(index) => Some(("vulkan", index)),
        }
    }

    pub(crate) fn matches_backend_name(self, name: &str) -> bool {
        let Some((backend, index)) = self.gpu() else {
            return name.eq_ignore_ascii_case("cpu");
        };
        let name = name.to_ascii_lowercase();
        name == format!("{backend}{index}") || name == format!("{backend}:{index}")
    }

    pub(crate) fn in_crisp_diagnostics(self, report: &str) -> bool {
        report
            .lines()
            .filter_map(|line| line.split_once(" name=")?.1.split_ascii_whitespace().next())
            .any(|name| self.matches_backend_name(name))
    }

    /// NeMo 0.3.1 numbers all GPU devices together, even with a named backend.
    pub(crate) fn nemo_argument(self, report: &str) -> Option<String> {
        let (backend, _) = self.gpu()?;
        let report: serde_json::Value = serde_json::from_str(report).ok()?;
        if report["features"][format!("backend_{backend}")] != true {
            return None;
        }
        report["devices"]
            .as_array()?
            .iter()
            .filter(|device| matches!(device["type"].as_str(), Some("gpu" | "integrated-gpu")))
            .position(|device| {
                device["name"]
                    .as_str()
                    .is_some_and(|name| self.matches_backend_name(name))
            })
            .map(|index| format!("{backend}:{index}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_known_devices_parse() {
        for value in ["cpu", "cuda:0", "vulkan:2"] {
            assert_eq!(value.parse::<Device>().unwrap().to_string(), value);
        }
        for value in [
            "auto",
            "cuda",
            "cuda:-1",
            "vulkan:2:3",
            "cpu:0",
            "vulkan:+1",
        ] {
            assert!(value.parse::<Device>().is_err(), "{value}");
        }
    }

    #[test]
    fn matches_backend_relative_indices() {
        let crisp = "    [0] cpu name=CPU desc=host\n    [1] gpu name=Vulkan0 desc=AMD\n    [2] gpu name=CUDA0 desc=NVIDIA\n    [3] gpu name=Vulkan1 desc=AMD\n";
        assert!(Device::Vulkan(1).in_crisp_diagnostics(crisp));
        assert!(!Device::Cuda(2).in_crisp_diagnostics(crisp));
        let nemo = r#"{"features":{"backend_cuda":true,"backend_vulkan":true},"devices":[{"name":"CPU","type":"cpu"},{"name":"Vulkan0","type":"integrated-gpu"},{"name":"CUDA0","type":"gpu"}]}"#;
        assert_eq!(
            Device::Cuda(0).nemo_argument(nemo).as_deref(),
            Some("cuda:1")
        );
        assert!(Device::Cuda(2).nemo_argument(nemo).is_none());
    }
}
