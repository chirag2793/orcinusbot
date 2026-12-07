# Running the server

OrcinusBot is under development. This is the current setup for trying it, not a production guide.

## Local edition

```sh
# Web app with the sign-in page switched on. `npx` fetches pnpm, so it need not be installed.
(cd apps/web && npx --yes pnpm@10 install && VITE_LOGIN_ENABLED=1 npx --yes pnpm@10 build)

export ORCINUS_API_TOKEN="$(openssl rand -hex 32)"   # you paste this into the sign-in page
export ORCINUS_WEB_DIR=apps/web/dist
export ORCINUS_LLM_PROVIDER=anthropic
export ORCINUS_LLM_API_KEY=...                       # your own key
export ORCINUS_ORG_RESIDENCY=other                   # see "Residency" below
cargo run -p server-local
```

Open <http://127.0.0.1:8081>. Set each bot's model to one your provider offers.

## Settings

| Variable | Default | Meaning |
| --- | --- | --- |
| `ORCINUS_API_TOKEN` | none | Sign-in token. Without it nobody can sign in. |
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
| `ORCINUS_SANDBOX_IMAGE` | `orcinusbot/guest:s1` | Guest image. |
| `ORCINUS_SANDBOX_MAX` | `4` | Most computers running at once. |
| `ORCINUS_SANDBOX_IDLE_SECS` | `900` | A computer unused this long is removed. Its files are kept. |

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
The containers have no network. There is no screen or browser yet. Files are in the
`*.sandboxes` folder next to the database.

Container isolation is meant for your own use, not for untrusted users.

## Web search

Bots are offered `web_search`, which sends the query to DuckDuckGo.

## Hosted edition

The server runs your bots' replies itself. `cargo run -p worker` is optional: it takes over runs
abandoned by a stopped server, using the same settings.

Also needs `ORCINUS_PG_URL`, `ORCINUS_AUDIT_KEK_HEX`, `ORCINUS_KMS_KEY_ID`,
`ORCINUS_APPROVAL_SEED_HEX` (64 hex characters), `AWS_REGION`, `AWS_ACCESS_KEY_ID` and
`AWS_SECRET_ACCESS_KEY`. Set `ORCINUS_TOMBSTONE_BUCKET` (with Object Lock) to enable erasure.
There is no browser sign-in for the hosted edition yet. It has not been run against real AWS.
