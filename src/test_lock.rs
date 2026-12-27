//! For tests only: shared by the unit tests here and the tests in `tests`.

use std::path::Path;

/// Takes away the read permission. Returns whether the file is now unreadable: the
/// superuser reads it anyway, and then a test expects the file to be read.
pub fn lock(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    std::fs::File::open(path).is_err()
}
