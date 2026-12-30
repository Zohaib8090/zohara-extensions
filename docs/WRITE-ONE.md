# Write an extension

An extension is a folder:

```
extension.json
hello            the program, in any language that Zohara OS can run
```

```json
{
  "format": 1,
  "id": "org.example.hello",
  "name": "Hello",
  "summary": "One button that presses Space",
  "publisher": "Your name",
  "version": "1.0",
  "run": "hello",
  "needs": { "overlay": 1, "keys": 1 }
}
```

`id` is a name you own, written backwards. `needs` lists every API it uses with the version. It may only use what is listed. An API that it can do
without goes in `"can-use"` instead: the extension starts without it.

### Options

What people may want to set goes in `"options"`. Settings shows it in the extension's row, and the extension gets the values with [`host/1.options`](API.md#host1-always-there), always ones that it allows itself.
A package with options depends on `zohara-extensions>=0.4.0`.

```json
"options": [
  { "id": "sound", "title": "Sound", "usual": "wood", "choices": [{ "id": "wood", "title": "Wooden blocks" }, { "id": "drops", "title": "Water drops" }] },
  { "id": "volume", "title": "Volume", "usual": 60, "from": 0, "to": 100, "unit": "%" },
  { "id": "up", "title": "When a key comes up", "explain": "A second, quieter sound", "usual": true }
]
```

With `choices` it is a list, with `from` and `to` a slider, and with neither a switch. `usual` is the value until the person sets one, and `explain` can be left out.

## In Rust

```rust
use zohara_extension::{Control, Event, Extension};

fn main() -> zohara_extension::Result {
    let mut zohara = Extension::start();
    zohara.show(&[Control::circle("space", 0.9, 0.8, 90.0).label("Space")])?;
    while let Some(event) = zohara.next() {
        match event {
            Event::Down(touch) if touch.control == "space" => zohara.press("Space")?,
            Event::Up(_) | Event::Cancel(_) => zohara.release_all()?,
            _ => {}
        }
    }
    Ok(())
}
```

## In Python, without any library

```python
#!/usr/bin/python3
import json, sys

def call(name, **values):
    print(json.dumps({"id": 0, "call": name, "with": values}), flush=True)

call("overlay/1.show", controls=[{"id": "space", "x": 0.9, "y": 0.8, "w": 90, "h": 90, "shape": "circle", "label": "Space"}])
for line in sys.stdin:
    event = json.loads(line).get("event")
    if event == "overlay/1.down":
        call("keys/1.press", key="Space")
    elif event in ("overlay/1.up", "overlay/1.cancel"):
        call("keys/1.release", key="Space")
```

## Try it

```sh
zohara-extensions check ./hello      # is the folder right?
zohara-extensions try ./hello        # run this one, with everything it asks for allowed, until Ctrl+C
```

`try` uses the same sandbox and the same checks as the real thing. It is for the person who writes the extension: everybody else gets extensions from the
Store.

## Put it in the Store

The package is called `zohara-extension-NAME`, puts its folder in `/usr/share/zohara/extensions/<id>/`, and depends on `zohara-extensions`.
`packaging/PKGBUILD` has the one for the touch controls to copy. How other people's extensions are reviewed is [not decided](NEXT.md).

## Ask for an API

If there is no API for what you need, open an issue called "API: what it is for" that says:

1. What the person should be able to do, in one sentence.
2. The calls and events you would like.
3. The least it could be allowed to see or do, and still work.
4. What somebody dishonest could do with it.

The fourth decides most. An API is added when its permission can be explained to a person in one sentence, and it stays for good once it has a number.
