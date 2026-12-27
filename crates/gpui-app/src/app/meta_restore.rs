//! Asks to restore `meta.db` from a backup when the app cannot start because it is damaged.

use std::error::Error;
use std::path::Path;

use db_pro_runtime::meta_recovery;
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};

/// Returns `true` when a backup was restored and startup is worth another try. A failure that is
/// not damage is left to the caller.
pub(crate) fn offer_restore(data_dir: &Path) -> Result<bool, Box<dyn Error>> {
    let meta_path = data_dir.join("meta.db");
    let Some(damage) = meta_recovery::damage(&meta_path)? else {
        return Ok(false);
    };
    let Some(backup) = meta_recovery::latest_backup(&meta_path)? else {
        MessageDialog::new()
            .set_level(MessageLevel::Error)
            .set_title("DB Pro cannot open its data")
            .set_description(format!(
                "{} is damaged ({damage}) and there is no backup. The file was left as it is.",
                meta_path.display()
            ))
            .show();
        return Ok(false);
    };
    let answer = MessageDialog::new()
        .set_level(MessageLevel::Warning)
        .set_title("Restore DB Pro data?")
        .set_description(format!(
            "{} is damaged ({damage}).\n\nRestore the backup {}? Changes made after it are not in it. \
             The damaged file is kept beside it.",
            meta_path.display(),
            backup.display()
        ))
        .set_buttons(MessageButtons::YesNo)
        .show();
    if answer != MessageDialogResult::Yes {
        return Ok(false);
    }
    meta_recovery::restore(&meta_path, &backup)?;
    Ok(true)
}
