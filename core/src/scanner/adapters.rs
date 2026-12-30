/// Which Bluetooth adapters to use. Only Linux lets a program choose: Apple
/// systems have one radio for all programs.
#[derive(Clone, Debug, Default)]
pub struct Adapters {
    listen: Vec<String>,
    connect: Vec<String>,
    /// The one that the recovery socket resets, if named.
    recovery: Option<String>,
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
            recovery: None,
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

    /// Names the adapter that the host recovery socket resets, so that others
    /// may connect to devices too. It must be one of those that connect.
    pub fn with_recovery(mut self, name: Option<String>) -> anyhow::Result<Self> {
        let Some(name) = name.map(|name| name.trim().to_owned()) else {
            return Ok(self);
        };
        let has = |names: &[String]| names.iter().any(|n| n.eq_ignore_ascii_case(&name));
        anyhow::ensure!(
            has(&self.listen) && name != "all",
            "--recovery-adapter {name} must also be an --adapter, written the same way"
        );
        anyhow::ensure!(
            self.connect.is_empty() || has(&self.connect),
            "--recovery-adapter {name} must also be a --connect-adapter, written the same way"
        );
        self.recovery = Some(name);
        Ok(self)
    }

    /// Whether more than one adapter may be in use.
    pub fn several(&self) -> bool {
        self.listen.len() > 1 || self.named().is_none()
    }

    pub fn is_default(&self) -> bool {
        self.listen.is_empty()
    }

    /// The one radio the host recovery socket can reset. `None` is the
    /// default adapter when no name was supplied.
    pub fn controller_recovery_adapter(&self) -> anyhow::Result<Option<&str>> {
        if !self.several() {
            return Ok(self.listen.first().map(String::as_str));
        }
        let selected = match (&self.recovery, self.connect.as_slice()) {
            (Some(name), _) => Some(name),
            (None, [connect]) => Some(connect),
            _ => None,
        };
        let (Some(listen), Some(selected)) = (self.named(), selected) else {
            anyhow::bail!(
                "with several adapters, the controller recovery socket requires explicit --adapter values, and a --recovery-adapter or exactly one --connect-adapter"
            );
        };
        let selected = listen
            .iter()
            .find(|name| name.eq_ignore_ascii_case(selected))
            .ok_or_else(|| anyhow::anyhow!("the recovery adapter must also be an --adapter"))?;
        Ok(Some(selected))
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
                .any(|c| c.eq_ignore_ascii_case(name) || c.eq_ignore_ascii_case(address))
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
        assert_eq!(default.controller_recovery_adapter().unwrap(), None);

        let single = new(&["hci0"], &[]).unwrap();
        assert_eq!(single.controller_recovery_adapter().unwrap(), Some("hci0"));

        let two = new(&["hci0", "00:00:5e:00:53:01"], &["00:00:5E:00:53:01"]).unwrap();
        assert!(two.several() && !two.is_default());
        assert!(two.connects("hci1", "00:00:5E:00:53:01"));
        assert!(!two.connects("hci0", "00:00:5E:00:53:02"));
        assert_eq!(
            two.controller_recovery_adapter().unwrap(),
            Some("00:00:5e:00:53:01")
        );

        let unrestricted = new(&["hci0", "hci1"], &[]).unwrap();
        assert!(unrestricted.controller_recovery_adapter().is_err());
        let two_connect = new(&["hci0", "hci1"], &["hci0", "hci1"]).unwrap();
        assert!(two_connect.controller_recovery_adapter().is_err());

        // Both connect, and one of them needs the resets.
        for connect in [&["hci0", "hci1"][..], &[]] {
            let named = new(&["hci0", "hci1"], connect)
                .unwrap()
                .with_recovery(Some("HCI1".into()))
                .unwrap();
            assert!(named.connects("hci0", "") && named.connects("hci1", ""));
            assert_eq!(named.controller_recovery_adapter().unwrap(), Some("hci1"));
        }
        let recovery = |listen: &[&str], connect: &[&str], name: &str| {
            new(listen, connect)
                .unwrap()
                .with_recovery(Some(name.into()))
        };
        assert!(recovery(&["hci0", "hci1"], &["hci0"], "hci1").is_err());
        assert!(recovery(&["hci0"], &[], "hci1").is_err());
        assert!(recovery(&["all"], &[], "all").is_err());

        let all = new(&["all"], &["hci1"]).unwrap();
        assert!(all.several() && all.named().is_none());
        assert!(all.connects("hci1", "") && !all.connects("hci0", ""));
        assert!(all.controller_recovery_adapter().is_err());

        assert!(new(&["all", "hci0"], &[]).is_err());
        assert!(new(&["hci0"], &["hci1"]).is_err());
        assert!(new(&[], &["hci1"]).is_err());
    }
}
