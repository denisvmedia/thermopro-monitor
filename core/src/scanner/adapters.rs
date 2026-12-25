/// Which Bluetooth adapters to use. Only Linux lets a program choose: Apple
/// systems have one radio for all programs.
#[derive(Clone, Debug, Default)]
pub struct Adapters {
    listen: Vec<String>,
    connect: Vec<String>,
}

impl Adapters {
    /// Each is a name such as hci0, an address, or `all` alone. None means the
    /// system's default adapter. `connect` are those of them that connect to
    /// devices, or none for every one; the others only listen.
    pub fn new(listen: Vec<String>, connect: Vec<String>) -> anyhow::Result<Self> {
        let clean = |names: Vec<String>| -> Vec<String> {
            names.iter().map(|name| name.trim().to_owned()).collect()
        };
        let adapters = Self {
            listen: clean(listen),
            connect: clean(connect),
        };
        let all = adapters.named().is_none();
        anyhow::ensure!(
            !adapters.listen.iter().any(|name| name == "all") || all,
            "--adapter all already includes the others"
        );
        for name in &adapters.connect {
            anyhow::ensure!(
                all || adapters.listen.iter().any(|a| a.eq_ignore_ascii_case(name)),
                "--connect-adapter {name} must also be an --adapter, written the same way"
            );
        }
        Ok(adapters)
    }

    /// Whether more than one adapter may be in use.
    pub fn several(&self) -> bool {
        self.listen.len() > 1 || self.named().is_none()
    }

    pub fn is_default(&self) -> bool {
        self.listen.is_empty()
    }

    /// The chosen ones, or `None` for all there are.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub(super) fn named(&self) -> Option<&[String]> {
        (self.listen != ["all"]).then_some(self.listen.as_slice())
    }

    /// Whether an adapter with this name and address connects to devices.
    #[cfg(any(target_os = "linux", test))]
    pub(super) fn connects(&self, name: &str, address: &str) -> bool {
        self.connect.is_empty()
            || self
                .connect
                .iter()
                .any(|c| c == name || c.eq_ignore_ascii_case(address))
    }
}

#[cfg(test)]
mod tests {
    use super::Adapters;

    #[test]
    fn adapters() {
        let new = |listen: &[&str], connect: &[&str]| {
            let own = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
            Adapters::new(own(listen), own(connect))
        };
        let default = new(&[], &[]).unwrap();
        assert!(default.is_default() && !default.several());
        assert!(default.connects("hci0", "00:00:5E:00:53:01"));

        let two = new(&["hci0", "00:00:5e:00:53:01"], &["00:00:5E:00:53:01"]).unwrap();
        assert!(two.several() && !two.is_default());
        assert!(two.connects("hci1", "00:00:5E:00:53:01"));
        assert!(!two.connects("hci0", "00:00:5E:00:53:02"));

        let all = new(&["all"], &["hci1"]).unwrap();
        assert!(all.several() && all.named().is_none());
        assert!(all.connects("hci1", "") && !all.connects("hci0", ""));

        assert!(new(&["all", "hci0"], &[]).is_err());
        assert!(new(&["hci0"], &["hci1"]).is_err());
        assert!(new(&[], &["hci1"]).is_err());
    }
}
