use serde::Deserialize;
use std::path::PathBuf;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Parser {
    Aleapp,
    Ileapp,
}

impl Parser {
    fn release(self) -> (&'static str, &'static str) {
        match self {
            Self::Aleapp => (
                "aleapp",
                "1680efc591ee99d522dfb7a2ff14f1f548a5967db708b5397532deb23a86ad27",
            ),
            Self::Ileapp => (
                "ileapp",
                "86ebf7b5635abf3ea0a9e7e2593abfa87fc2f8e5c09ed57a234ec40333a51344",
            ),
        }
    }

    fn path(self) -> Result<PathBuf, String> {
        let (name, _) = self.release();
        let desktop = std::env::current_exe().map_err(super::error)?;
        Ok(desktop
            .parent()
            .ok_or("Cannot locate the application directory.")?
            .join("mobile-parsers")
            .join(name)
            .join(format!("{name}.exe")))
    }
}

#[tauri::command]
pub(super) fn portable_parser_status() -> serde_json::Value {
    let supported = cfg!(all(target_os = "windows", target_arch = "x86_64"));
    let present = |parser: Parser| supported && parser.path().is_ok_and(|p| p.is_file());
    serde_json::json!({"supported":supported, "aleapp":present(Parser::Aleapp),"ileapp":present(Parser::Ileapp)})
}

#[tauri::command]
pub(super) async fn launch_portable_parser(
    app: tauri::AppHandle,
    parser: Parser,
) -> Result<serde_json::Value, String> {
    if !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        return Err("The portable parser pack requires Windows x64.".into());
    }
    super::work(move || {
        super::workflows::tracked(&app, "open_portable_mobile_parser", || {
            let path = parser.path()?;
            let (_, expected) = parser.release();
            if omnirecovery::verify_file(&path)
                .map_err(super::error)?
                .sha256
                != expected
            {
                return Err("The parser executable differs from the reviewed release.".into());
            }
            std::process::Command::new(&path)
                .current_dir(path.parent().ok_or("Invalid parser directory.")?)
                .env_remove("PYTHONHOME")
                .env_remove("PYTHONPATH")
                .spawn()
                .map_err(super::error)?;
            Ok(serde_json::json!({"parser":parser.release().0, "release":"2026.5.0"}))
        })
    })
    .await
}
