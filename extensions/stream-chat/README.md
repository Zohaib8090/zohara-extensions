# Stream chat

What the viewers of your own stream write, see-through over the game, so that you can read it without a second screen. It only reads: it writes nothing and moderates
nothing.

- **The chat** lets every click and touch through to the game.
- **The small handle at its corner** is the one thing that does not. Drag it to move the chat; near an edge it goes to the corner by itself. Press it for the menu: size,
  how clear it is, hiding it, and signing in.
- What moderators delete goes from the screen too.
- In a flood of messages it shows eight in a second and leaves out the oldest. Long ones are cut.

If your streaming program captures the whole screen, your viewers see the chat too. Capture only the game if you do not want that.

## Twitch

Press the handle, then **Sign in**. It shows a code; type it at twitch.tv/activate, on your phone if you like. It asks for one right, to read chat, and then reads
the chat of your own channel.

It has to be signed in because Twitch wants that. There is a way without, which many programs use, but it is not in Twitch's documents, and
[the agreement for developers](https://legal.twitch.com/legal/developer-agreement) (XI, I) allows only what is.

## YouTube

YouTube lets programs read chat with a key that is free and your own:

1. In [Google Cloud](https://console.cloud.google.com/), make a project and switch on **YouTube Data API v3** for it.
2. Under **Credentials**, make an **API key**, and restrict it to that API.
3. Write it into `~/.local/share/zohara/extensions/os.zohara.stream-chat/youtube.json`, with your channel:

```json
{
  "key": "…",
  "channel": "@yourname"
}
```

In place of the name you can write the link of one stream; an unlisted stream is found only that way. The key never leaves your computer except to YouTube.

A key has 10,000 points a day, and one look into the chat costs 5. It looks every 8 seconds while people write and every 15 when they do not, so messages come
that much later, and a day's points last between four and eight hours.

## What it keeps

In its own folder: where the chat is, the sign-in for Twitch, and your YouTube key, readable by you alone. Messages are never written down. **Sign out** deletes the
sign-in here and tells Twitch to forget it.

## For whoever builds it

Twitch gives each program a client ID. Register one at [dev.twitch.tv/console](https://dev.twitch.tv/console/apps) (the account needs two-factor sign-in):

- **OAuth redirect URL**: `http://localhost`. It is not used, but the page wants one.
- **Category**: Chat Bot or Application Integration.
- **Client type**: **Public**. With the other one it does not work without a secret, which a program that everybody can read cannot have.

Then put the client ID into `services.json`, and take "Twitch is not available yet" out of `extension.json` and `packaging/PKGBUILD`. Without it, Stream chat says that Twitch is not available in this version yet, and YouTube works all the same.

## License

MIT
