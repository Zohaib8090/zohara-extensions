# How the packages get to people

`packaging/PKGBUILD` makes one package for the program (`zohara-extensions`) and one for each extension (`zohara-extension-…`).
A keyboard theme is an extension too: add its folder to `keyboard-themes/` and its name to `_themes` there. When these packages are published for the first time,
`zohara-packages` has to keep their names out of `apps.json`, as it does for the touch controls.

1. A push to `main` runs **Build Zohara Extensions**. It builds against the day of Arch that the channels stand on, runs the tests, installs the
   packages once and keeps them.
2. `zohara-packages` looks for a new green build every 20 minutes (`poll-extensions.yml`) and publishes it to **alpha**.
3. Beta and stable are chosen by hand: in `zohara-packages`, Actions > Publish Zohara Package.

**While this repository is private**, `zohara-packages` cannot see its builds. It needs the secret `EXTENSIONS_READ_TOKEN` there: a fine-grained
token for this repository alone, with Actions set to read-only. Once the repository is public, no token is needed. The packages themselves can be
downloaded by anyone in both cases.

Settings shows its switch only on a channel that has `zohara-extensions`, and the Store shows its button only while that switch is on.
