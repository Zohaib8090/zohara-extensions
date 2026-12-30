use std::path::{Path, PathBuf};
use std::process::ExitCode;

use zohara_extension_protocol::apis::Apis;
use zohara_extension_protocol::choices;
use zohara_extension_protocol::manifest::Manifest;
use zohara_extensions::host::{Setup, run};
use zohara_extensions::network::StandIn;

const EXTENSIONS: &str = "/usr/share/zohara/extensions";

const HELP: &str = "Zohara Extensions. Settings starts this; you only need it to write an extension.

  zohara-extensions run          start the extensions that are on in Settings, unless all of them are off
  zohara-extensions check DIR    say what is wrong with an extension
  zohara-extensions try DIR      run one extension with everything it asks for allowed, until Ctrl+C

  --apis FILE         another api.json
  --extensions DIR    another folder of installed extensions (for tests)
  --stand-in ADDRESS FILE
                      connect here and not to the internet, and trust this certificate (for tests)";

struct Options {
    words: Vec<String>,
    apis: Option<PathBuf>,
    extensions: PathBuf,
    stand_in: Option<StandIn>,
}

fn options() -> Result<Options, String> {
    let mut found = Options { words: Vec::new(), apis: None, extensions: EXTENSIONS.into(), stand_in: None };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut path = || args.next().map(PathBuf::from).ok_or(format!("{arg} needs a path"));
        match arg.as_str() {
            "--apis" => found.apis = Some(path()?),
            "--extensions" => found.extensions = path()?,
            "--stand-in" => {
                let address = path()?.to_str().and_then(|a| a.parse().ok()).ok_or("--stand-in needs an address")?;
                found.stand_in = Some(StandIn { address, certificate: path()? });
            }
            _ if arg.starts_with('-') && !matches!(arg.as_str(), "--help" | "--version") => {
                return Err(format!("there is no {arg}"));
            }
            _ => found.words.push(arg),
        }
    }
    Ok(found)
}

fn start() -> Result<(), String> {
    let options = options()?;
    let apis = || options.apis.as_deref().map_or_else(Apis::read, Apis::read_from);
    match options.words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["run"] => {
            let choices = choices::file().ok_or("there is no home folder")?;
            run(Setup {
                apis: apis()?,
                extensions: options.extensions.clone(),
                choices: Some(choices),
                stand_in: options.stand_in.clone(),
            })
        }
        ["check", folder] => {
            let m = Manifest::read(Path::new(folder), true)?;
            let apis = apis()?;
            for (api, version) in m.all() {
                if !apis.apis.get(api).is_some_and(|a| a.versions.contains_key(&version)) {
                    return Err(format!("there is no {api} with version {version}"));
                }
            }
            println!("{} {} is fine", m.name, m.version);
            Ok(())
        }
        ["try", folder] => {
            let folder = std::fs::canonicalize(folder).map_err(|e| format!("{folder}: {e}"))?;
            if Manifest::read(&folder, true)?.run.is_none() {
                return Err("a keyboard theme has nothing to run: use check, and choose it in Settings".into());
            }
            run(Setup { apis: apis()?, extensions: folder, choices: None, stand_in: options.stand_in.clone() })
        }
        ["--version"] => {
            println!("zohara-extensions {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        ["--help"] => {
            println!("{HELP}");
            Ok(())
        }
        _ => Err(HELP.into()),
    }
}

fn main() -> ExitCode {
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("zohara-extensions: {e}");
            ExitCode::FAILURE
        }
    }
}
