# countdown on the homelab

The stack runs on the homelab mini (arm64) as a Dockge stack at
`~/docker/countdown`. It is tailnet-only:
https://countdown.anteater-loggerhead.ts.net. It has no LAN port.

- `compose.yaml`: the app plus a Tailscale sidecar. The sidecar's
  `tailscale serve` terminates HTTPS and proxies to the app on
  `127.0.0.2:8787`. The app gets an explicit env allowlist, never the
  whole `.env`.
- `serve.json`: the serve config. Funnel is off.
- `backup.sh` and `com.zachbanks.countdown-backup.plist`: the nightly
  backup (04:20) to `~/backups/countdown/`, kept 14 days.

## Image

GitHub Actions builds `ghcr.io/zachbanks/countdown` for linux/arm64 on
each `v*` tag (`latest` and the version) and on manual runs (the branch
name and `sha-…`). Pin a version with `COUNTDOWN_TAG` in `.env`.

## Secrets

Put them in `~/docker/countdown/.env` (mode 600). Never commit it.

| Key | Needed |
|---|---|
| `COUNTDOWN_API_TOKEN` | Yes. For `/api/v1` (dcalc, Raycast). |
| `COUNTDOWN_HA_WEBHOOK_URL` | Optional. Home Assistant alerts; can be set in Settings instead. |
| `COUNTDOWN_PUSHOVER_TOKEN`, `COUNTDOWN_PUSHOVER_USER` | For Pushover alerts. |
| `TS_AUTHKEY` | Only to log the node in again. |

Generate the API token on the host, so it is never printed:

    umask 077; echo "COUNTDOWN_API_TOKEN=$(openssl rand -hex 32)" >> .env

After a `.env` change, run `docker compose up -d app`.

## First install

1. Copy `compose.yaml`, `serve.json` and `backup.sh` to
   `~/docker/countdown/`, and write `.env`.
2. `docker volume create countdown_ts-state`.
3. Log the node in. Either put a `TS_AUTHKEY` in `.env`, or log in
   from a throwaway container on the state volume:

       docker run -d --rm --name countdown-login \
         -v countdown_ts-state:/var/lib/tailscale --hostname countdown \
         tailscale/tailscale:v1.104.7 sh -c "tailscaled \
         --tun=userspace-networking --statedir=/var/lib/tailscale \
         --socket=/tmp/tailscaled.sock"
       docker exec countdown-login tailscale --socket=/tmp/tailscaled.sock \
         up --hostname=countdown --timeout=0

   Open the printed URL, then `docker stop countdown-login`.
4. `docker compose up -d`.
5. Install the backup job:

       mkdir -p ~/backups/countdown
       cp com.zachbanks.countdown-backup.plist ~/Library/LaunchAgents/
       launchctl bootstrap gui/$(id -u) \
         ~/Library/LaunchAgents/com.zachbanks.countdown-backup.plist

## Restore

    gunzip -c ~/backups/countdown/countdown-<stamp>.db.gz > countdown.db
    docker compose stop app
    docker run --rm -v countdown_data:/data -v "$PWD":/in alpine \
      sh -c 'rm -f /data/countdown.db-wal /data/countdown.db-shm &&
             cp /in/countdown.db /data/countdown.db && chown 10001 /data/countdown.db'
    docker compose start app
