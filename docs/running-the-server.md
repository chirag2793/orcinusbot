# Running the server

OrcinusBot is under development. This is the current setup for trying it, not a production guide.

## Local edition

```sh
# Web app with the sign-in page switched on. `npx` fetches pnpm, so it need not be installed.
(cd apps/web && npx --yes pnpm@10 install && VITE_LOGIN_ENABLED=1 npx --yes pnpm@10 build)

export ORCINUS_WEB_DIR=apps/web/dist
export ORCINUS_LLM_PROVIDER=anthropic
export ORCINUS_LLM_API_KEY=...                       # your own key
export ORCINUS_ORG_RESIDENCY=other                   # see "Residency" below
cargo run -p server-local
```

Open <http://127.0.0.1:8081>. Set each bot's model to one your provider offers.

### Signing in

The first time the server starts it creates an owner account, username `admin` and password `admin`,
and keeps it (as an Argon2id hash, mode 0600) in `<database>.credentials.json`.

- The starting password only works from the computer the server runs on. From anywhere else it is
  refused until you have chosen your own.
- The first sign-in goes straight to a "Choose a new password" page. Nothing else in the app, and no
  API call, works until you have done that. New passwords need at least 10 characters and cannot be
  `admin`, the username or the current password. Changing it signs out other browsers.
- Five wrong attempts lock sign-in for a minute.
- Forgot it? Delete `<database>.credentials.json` and restart: `admin` / `admin` is back, with the
  same forced change.
- `ORCINUS_API_TOKEN` still works as an alternative ("Use the install token instead" on the page).
  You only need it for scripts that call the API directly.

## Settings

| Variable | Default | Meaning |
| --- | --- | --- |
| `ORCINUS_API_TOKEN` | none | Optional install token, for scripts and as a recovery sign-in. Hosted edition requires it. |
| `ORCINUS_BIND_ADDR` | `127.0.0.1:8081` (hosted `:8080`) | Listen address. |
| `ORCINUS_ALLOWED_ORIGINS` | the listen address | Browser origins allowed to open a WebSocket. |
| `ORCINUS_WEB_DIR` | none | Built web app to serve. |
| `ORCINUS_DB_PATH` | see `server-local` | Local database file. |
| `ORCINUS_DB_PASSPHRASE` | none | Derives the local keys from a passphrase. Without it they live in the OS keychain. |
| `ORCINUS_LLM_PROVIDER` | none | `anthropic`, `openai`, `gemini`, `deepseek` or `openai-compat`. Unset: every run fails. |
| `ORCINUS_LLM_API_KEY` | none | Provider key. |
| `ORCINUS_LLM_BASE_URL` | vendor address | Required for `openai-compat`. Plain `http` is accepted on localhost only. |
| `ORCINUS_LLM_REGION` | unknown | Region of the provider endpoint. |
| `ORCINUS_ORG_RESIDENCY` | `eu` | `eu` or `other`. |
| `ORCINUS_SANDBOX` | off | `docker` gives each bot its own computer (local edition only). |
| `ORCINUS_SANDBOX_IMAGE` | `orcinusbot/guest:013` (`s1` when browser mode is off) | Guest image. |
| `ORCINUS_SANDBOX_BROWSER` | on | `0` runs terminal-only computers: the `s1` image and the plain container profile, with no browser. |
| `ORCINUS_TAVILY_API_KEY`, `ORCINUS_BRAVE_API_KEY`, `ORCINUS_EXA_API_KEY`, `ORCINUS_YOUCOM_API_KEY`, `ORCINUS_FIRECRAWL_API_KEY` | unset | Enables that provider for the `web_search` tool and makes it the default. Without any key, search uses DuckDuckGo's free instant-answer endpoint, which returns nothing for general queries. |
| `ORCINUS_SEARCH_PROVIDER` | first keyed provider | Picks the default provider (`tavily`, `brave`, `exa`, `youcom`, `firecrawl`, `duckduckgo`). Ignored if not configured. |
| `ORCINUS_SANDBOX_CPUS`, `ORCINUS_SANDBOX_MEMORY_MB`, `ORCINUS_SANDBOX_PIDS`, `ORCINUS_SANDBOX_DISK_MB` | `2`, `2048`, `512`, `4096` | What one computer may use. Installing and building software needs more than browsing. |
| `ORCINUS_LOCAL_BROWSER_BIN` | first of `google-chrome`, `chromium`, `brave-browser`, `microsoft-edge` on `PATH` | The browser used for the local browser (spec 016). The bot can use it only after you turn it on in the chat for that bot. |
| `ORCINUS_LOCAL_BROWSER_HEADLESS` | off | `1` hides the window (tests, machines without a display). |
| `ORCINUS_SANDBOX_MAX` | `4` | Most computers running at once. |
| `ORCINUS_SANDBOX_IDLE_SECS` | `900` | A computer unused this long is removed. Its files are kept. |
| `ORCINUS_EVENT_POLL_SECS` | `60` | How often connected apps are checked for new events. |

`ORCINUS_API_TOKEN`, `ORCINUS_LLM_API_KEY` and `ORCINUS_DB_PASSPHRASE` can instead be read from a
file named by `<NAME>_FILE`.

## Residency

The default is `eu`, which is fail-closed: a provider reached with your own key has unverified data
retention, so every run is blocked. Choose `other` only if that is acceptable for your data. There
is no setting yet for a recorded waiver.

## Bot computers

Needs Linux and Docker. Build the guest image once:

```sh
rustup target add x86_64-unknown-linux-musl
./scripts/build-guest-image.sh
```

Then start the server with `ORCINUS_SANDBOX=docker`. Bots get `shell_exec`, `read_file` and
`write_file`, and the Computer panel gets a terminal. Commands that write ask for your approval.
The container has no network interface of its own; the internet is reachable only through the filtered
proxy (see below). Each computer also has a real browser and a graphical desktop. Files are in the
`*.sandboxes` folder next to the database.

Container isolation is meant for your own use, not for untrusted users.

## Background tasks

A bot can hand longer work to a background task. The chat shows how many are running; open one to
see its steps or cancel it. The result is posted into the conversation. Up to three run at once per
conversation. Cancelling a reply does not cancel tasks it already started.

## Web search

Bots are offered `web_search`, which sends the query to DuckDuckGo.

## Hosted edition

The server runs your bots' replies itself. `cargo run -p worker` is optional: it takes over runs
abandoned by a stopped server, using the same settings.

Also needs `ORCINUS_PG_URL`, `ORCINUS_AUDIT_KEK_HEX`, `ORCINUS_KMS_KEY_ID`,
`ORCINUS_APPROVAL_SEED_HEX` (64 hex characters), `AWS_REGION`, `AWS_ACCESS_KEY_ID` and
`AWS_SECRET_ACCESS_KEY`. Set `ORCINUS_TOMBSTONE_BUCKET` (with Object Lock) to enable erasure.
There is no browser sign-in for the hosted edition yet. It has not been run against real AWS.

## Routines, memory, skills and receipts

There is no screen for creating these yet. Use the API with `Authorization: Bearer <token>`; the
full list is in `apps/web/openapi/orcinus-api.openapi.json`.

| Path | Purpose |
| --- | --- |
| `/v1/routines` | List and create; `{id}/toggle`, `{id}/trigger`, `{id}/runs`, `{id}/forecast`. |
| `/v1/memories` | List, edit, delete, and approve pending ones. |
| `/v1/skills` | List, publish, allow for a bot, revoke. |
| `/v1/proposals` | Review taught skills. |
| `/v1/runs/{id}/receipt` | Signed record of a finished run. |
| `/v1/receipts/public-key` | Key for checking receipts offline. |

Check a receipt with `receipt-verify receipt.json --pubkey key-file`.

A routine that was due while the server was stopped follows its catch-up setting: run the latest
missed time once (default), run the latest few, or skip.

### Webhooks

`GET /v1/routines/{id}/webhook` returns the secret. Send `POST /v1/hooks/{id}` with:

- `x-orcinus-timestamp`: Unix time in seconds.
- `x-orcinus-delivery`: a unique id; repeats are ignored.
- `x-orcinus-signature`: `sha256=` followed by the hex HMAC-SHA256 of `v1:{timestamp}:{body}`.

The body may be at most 256 KiB.

## Headless Linux

```sh
openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:3072 -out sign.key   # keep private
openssl pkey -in sign.key -pubout -out sign.pub

cargo build --release --locked -p server-local -p orcinus-receipts
ORCINUS_SIGN_KEY=sign.key dist/package.sh                                     # writes to target/dist
```

The web app is included only if pnpm is installed and `apps/web` dependencies are in place.

On the target machine, unpack the tarball and run `sudo ./install.sh install --pubkey sign.pub`
(later, `upgrade` or `rollback`). Settings go in `/etc/orcinus/orcinus.env`; secrets are separate
root-only files that the installer creates.

## Bot Computer (Browser, Live Screen & Take Control)

With `ORCINUS_SANDBOX=docker`, each bot gets its own computer with a real Chromium. The browser's own process sandbox stays on; there is no `--no-sandbox`.

**Host requirements**

- Docker (or a compatible engine) reachable from the server.
- The kernel must allow unprivileged user namespaces, because Chromium's sandbox uses them. On Ubuntu 24.04 and later run `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0` (persist it in `/etc/sysctl.d/`). If it is blocked, the browser fails to start and the error says why.

**Set up**

1. Build the guest image: `./scripts/build-guest-image.sh`. It builds a static `sandboxd`, then an Alpine image with Chromium (the Chromium version is whatever Alpine ships; it is not pinned yet).
2. Start `server-local` with `ORCINUS_SANDBOX=docker`. Browser mode and the `orcinusbot/guest:013` image are the defaults; set `ORCINUS_SANDBOX_BROWSER=0` for terminal-only computers.
3. Open **Live View** for the running sandbox (`/v1/sandboxes/{id}/stream`, defaulting to **View-only**): you watch live PNG screen updates, which are never written to disk or the database.
4. When the bot pauses at a sign-in, OTP, or CAPTCHA (`ask_human` -> `NeedsAttention`), click **Take control** (`POST /v1/sandboxes/{id}/lease`), use the pointer, keyboard and scroll, then **Done — Hand back** (`POST /v1/runs/{id}/help/resolve` + lease release). The run resumes from its saved step.
5. Manage per-bot files (`/v1/bots/{id}/files`, 10 MiB cap), clear the encrypted profile (`DELETE /v1/bots/{id}/profile`), or set per-bot egress rules (`PUT /v1/bots/{id}/egress`).

**Network access.** The computer has no network interface. Everything goes through a tunnel to the host, which checks every connection: private, loopback, link-local and metadata addresses are always refused. With no egress rules a bot can reach any public site; with any `allow` rule it can reach only those domain suffixes (`block` rules always win). Rule changes apply to the next connection. A computer is never started before its bot's rules are loaded.

**Limits.** One tab, 1280×800 viewport, 3 MiB browser profile (a larger profile is refused with an error rather than saved), HTTPS is tunnelled so policy is by host name.

**Checking your setup against a real browser** (needs Docker, the image above and internet):

```text
cargo test -p orcinus-tests --test integration browser_live_013 -- --ignored --nocapture --test-threads=1
```


## The desktop

Each computer has a 1280x800 virtual screen with a window manager (Xvfb and openbox). Bots use it
through `desktop_run`, `desktop_windows`, `desktop_screenshot`, `desktop_click`, `desktop_type`,
`desktop_key` and `desktop_focus`. The screen starts the first time a bot uses it, and apps run as
the same unprivileged user as the shell, inside the same container limits. Screenshots are saved under
`screenshots/` in the workspace. The bot reads the window list, not the pixels, so it works best with
apps it can also check from files or the shell. It cannot yet look at the screen the way a person does.

## Talking to a bot while it works

You can send a message while a bot is busy. It reads the message before its next step and changes
course without starting over; it is told the message arrived mid-work. If the message arrives while
the bot is writing its final answer, a follow-up run answers it, so nothing goes unanswered. Messages
sent while a run is waiting for your approval start their own run, as before.

Bots also keep their own task list (`update_plan`). It shows in the activity view as a checklist and
is stored with the run, so it survives a restart. It does not carry over to a later run.

## Pages

A bot can write a report or summary as a page (`publish_page`: Markdown, one slug per report) and update
the same page next time. Everyone in the organisation can read pages under **Pages** in the app; they are
shown as sanitised text, and a page written after the bot read untrusted content says so. Pages are
stored sealed like messages, are not public links, and can be deleted from the Pages view.

## Several bots working together

A bot in a normal conversation can use `list_bots`, `delegate_to_bot`, `message_bot` and `create_bot`.
Delegating starts the other bot on a job in the background, with its own computer and permissions.
`message_bot` keeps a conversation with that bot: each message carries the recent exchange, the reply
is posted in your conversation, and the asking bot gets a turn to answer it. After three such turns in
a row without a person writing, the bots stop and wait for you. Creating a bot asks for your approval.
The Team and background tasks list in the chat shows who is working on what. Bots that were started by
another bot cannot start more.

`delegate_to_bot` and `message_bot` accept `share_computer`, which lends the bot your bot's computer
(browser, desktop and files) for that job; it asks for approval. Write `@BotName` at the start of a
message to send it straight to that bot. An unfinished plan from the previous run of a conversation is
carried into the next one.

## Connecting an account with OAuth

In **Connectors**, enter the client ID (and client secret, if your provider requires one) of an OAuth
app you created with that provider, then press **Connect**. A sign-in tab opens; when you approve, the
provider redirects to `/v1/oauth/callback` on this server, which exchanges the code (PKCE) and stores the
tokens in the vault. The redirect URL to register with the provider is
`http://127.0.0.1:8081/v1/oauth/callback` on the local edition. The client secret is kept in the vault,
never returned by the API. Pending sign-ins expire after ten minutes and work once. Tokens are not
refreshed automatically yet; when one expires, press Connect again.

## The computer's shell and the internet

A bot's shell reaches the internet through the same filtered proxy as its browser, so `git`, `curl`,
`pip` and `npm` work, and compilers are installed. The container itself has no network interface.

- Private, loopback, link-local and cloud-metadata addresses are refused. Every destination is logged.
- The bot's Blocked-sites list applies. An allow rule restricts the bot to those sites only.
- The root filesystem is read-only and the user is not root, so system packages (`apk`) cannot be
  installed. Install into the workspace: `pip install --user`, `npm install`, or a virtualenv. Caches
  and installs persist in the bot's workspace.
- Rebuild the image with `scripts/build-guest-image.sh` after pulling this change. A computer that is
  already running keeps its old image until it idles out (15 minutes by default).

## Choosing a model

When you create or configure a bot, the model list comes from your provider: the server asks it which
models your key can use (`GET /v1/models`, cached for five minutes) and new bots start on
`ORCINUS_LLM_MODEL` if set, otherwise the provider's first model. If the provider can't list models,
the field becomes a text box for a model ID. OpenAI's list is narrowed to chat models.

## Interface

**Settings → Interface → Advanced tools** shows Usage, Live View, Vault and the full detail of each
step. Simple, the default, hides them; nothing is lost by switching. A bot's settings, the threads
other bots opened with it, and its pages are in one panel: open it with the settings button in the
chat header.

## Handing work to other bots

- A task that fails now says why on its row in the task panel (and in the report posted back
  to the asking conversation), instead of a generic "did not finish".
- Every task row has an **Open** button that jumps to the task's own conversation when it is
  listed under its bot (threads and delegations); otherwise it opens the task's activity window.
- When three tasks are already running, or the target bot is still answering your earlier
  message, a new handoff **waits** instead of being rejected. Up to five can wait per
  conversation; each starts when a slot frees. Waiting handoffs are remembered in memory, so
  after a server restart they start only once their 24-hour hold expires.

## Undoing a file write

Bots write files without asking. Each write shows **Undo** beside it in the conversation: it puts the
file back as it was, or removes it if the write created it. The last 20 writes per bot are kept in
memory (files over 1 MiB are written without an undo), so undo stops working after a server restart.

## When a bot asks first

Routine work on the bot's own computer just goes ahead: searching, reading and writing files in its
workspace, running commands in its shell, using its virtual desktop, and typing and clicking in its
browser. That computer has no network of its own, a read-only system, and no access to your machine.

A bot stops for your approval before anything with consequences: sending or posting (a message, an
email, a form submit), spending money, deleting, using a stored secret, changing credentials, creating
a bot, lending its computer to another bot, and anything it does in the visible browser on your own
computer. Tools a connector declares as writes ask too. Your own rules for a bot still apply on top.

## Upcoming

- **Slack channel.** Talk to a bot from Slack DMs and `@mentions` through a Slack app in Socket Mode
  (no public URL needed). It would only see messages sent to the bot, treat Slack text as untrusted,
  and keep its tokens in the vault. Not started.
- **Automatic OAuth token refresh** for connectors connected with one-click OAuth.
- **`@mention` autocomplete** in the chat composer.
