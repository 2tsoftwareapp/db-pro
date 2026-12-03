#[cfg(target_os = "linux")]
mod linux;

pub(crate) struct Entry(PlatformEntry);

enum PlatformEntry {
    #[cfg(target_os = "linux")]
    Linux(linux::PersistentEntry),
    #[cfg(not(target_os = "linux"))]
    Native(keyring::Entry),
}

impl Entry {
    pub(crate) fn new(service: &str, user: &str) -> Result<Self, keyring::Error> {
        #[cfg(target_os = "linux")]
        {
            linux::PersistentEntry::new(service, user).map(|entry| Self(PlatformEntry::Linux(entry)))
        }
        #[cfg(not(target_os = "linux"))]
        {
            keyring::Entry::new(service, user).map(|entry| Self(PlatformEntry::Native(entry)))
        }
    }

    pub(crate) fn set_password(&self, password: &str) -> Result<(), keyring::Error> {
        match &self.0 {
            #[cfg(target_os = "linux")]
            PlatformEntry::Linux(entry) => entry.set_password(password),
            #[cfg(not(target_os = "linux"))]
            PlatformEntry::Native(entry) => entry.set_password(password),
        }
    }

    pub(crate) fn get_password(&self) -> Result<String, keyring::Error> {
        match &self.0 {
            #[cfg(target_os = "linux")]
            PlatformEntry::Linux(entry) => entry.get_password(),
            #[cfg(not(target_os = "linux"))]
            PlatformEntry::Native(entry) => entry.get_password(),
        }
    }

    pub(crate) fn delete_credential(&self) -> Result<(), keyring::Error> {
        match &self.0 {
            #[cfg(target_os = "linux")]
            PlatformEntry::Linux(entry) => entry.delete_credential(),
            #[cfg(not(target_os = "linux"))]
            PlatformEntry::Native(entry) => entry.delete_credential(),
        }
    }
}
