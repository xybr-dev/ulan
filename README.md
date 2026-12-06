# Ulan

Rain and thunderstorm status for a location in the Philippines, as one short line a phone can show. Built on [Laravel for Rust](https://laravel.com/rust/docs).

Ulan reads the thunderstorm advisories and watches that DOST-PAGASA publishes on its Visayas regional page. Given a latitude and longitude, it tells you whether storms are expected or already happening in the municipality you are in or near, and for how long.

```text
GET /api/status?lat=10.5487&lon=124.797

Rain now in Hilongos (9 km away), may persist until 3:52 PM.
```

It was made because the notifications from [Panahon](https://apps.apple.com/ph/app/panahon-weather-app/id6761808753), PAGASA's weather app, are long enough for iOS to cut off, and it notifies about places that don't involve you. The intended client is an [iOS Shortcut](docs/ios-shortcut.md), but anything that can make an HTTP request works.

> [!WARNING]
> Ulan is not an official PAGASA service and is not affiliated with it. It reads a public web page that PAGASA does not offer as an API, so it can break when that page changes, and it only knows what PAGASA has already published. A `clear` answer does not mean dry weather. Do not use it for safety decisions.

## Before you start

- A GitHub account and a [Laravel Cloud](https://laravel.com/cloud) account.
- To run it on your own machine as well: Rust 1.99 or newer.
- Optional, to protect the endpoint with a secret: a domain on Cloudflare. See [Protect it with a secret](#protect-it-with-a-secret-optional).

Ulan needs no database, Redis or queue. Nothing is stored except a short in-memory cache of PAGASA's page.

## Run it locally

```sh
cargo run -- key:generate   # creates .env from .env.example with an APP_KEY
cargo run                   # serves http://127.0.0.1:8000
```

```sh
curl "http://127.0.0.1:8000/api/status?lat=10.5487&lon=124.797"
```

The first build takes several minutes. Run the checks with `cargo test` and `cargo clippy --all-targets`.

## Deploy to Laravel Cloud

1. **Fork this repository** on GitHub, or push a copy to your own account.

2. **Create an application in Laravel Cloud** and connect your repository. Cloud knows how to run Laravel for Rust: it presets the build and the environment variables Ulan needs, including `APP_URL`, and it picks the listening address and port. Ulan has no frontend, database or migrations, so there is nothing else to configure.

3. **Deploy**, then check it:

   ```sh
   curl -i "https://<your-address>/up"
   curl -i "https://<your-address>/api/status?lat=10.5487&lon=124.797"
   ```

   `/up` should answer `200`. `/api/status` should answer `200` with JSON.

4. **Add your own domain** if you want one. Add it in Cloud and redeploy, and Cloud points `APP_URL` at it. Until that redeploy, requests to the new domain get a `400`, for the reason below.

### Which hosts Ulan answers

Laravel only answers requests for hosts it trusts, and answers every other host with `400 Bad Request`. By default it trusts the host in `APP_URL` and its subdomains, so on Cloud it follows whatever address the environment is using. `/up` answers on any host. Nothing is checked when `APP_ENV=local`.

Ulan doesn't change this, so there is nothing to configure: the address Cloud gives the environment is the one it answers on. If you add a domain, the redeploy that updates `APP_URL` is what lets Ulan answer on it.

### Running it

If an environment scales to zero when idle, the first request after a quiet period wakes it. Laravel's [benchmark](https://laravel.com/blog/laravel-rust-benchmark) puts the median wake-from-sleep time at about 154 ms, and the 99th percentile at 363 ms, which is negligible. That figure leaves out the request itself: the in-memory page cache is empty after a sleep, so the first request also fetches PAGASA's page, which took about 1.5 seconds in a local test.

Logs appear on Cloud's Logs page. Every rejected request is logged as a `request rejected` warning with its status, path, host and reason, but without the query string, because that holds your coordinates. A `400` that you can't explain is usually `the host ... isn't trusted`: check that `APP_URL` is the address you are calling.

## Protect it with a secret (optional)

Without this, anyone who learns your URL can call the endpoint. It only returns public PAGASA data, but each call costs you compute, and the query string carries a location. The secret needs a domain you own, because the check happens at Cloudflare, before the request reaches Cloud.

1. Put your domain on Cloudflare and point a hostname at your Cloud environment, with the proxy turned on. Add the domain in Cloud and redeploy, so `APP_URL` follows it and Ulan answers on that hostname.
2. Make a long random secret, for example with `openssl rand -base64 24`.
3. In Cloudflare, add a custom security rule with the action **Block** that matches requests to your hostname whose `X-api-secret` header is missing or isn't the secret:

   ```text
   (http.host eq "ulan.example.com" and all(http.request.headers["x-api-secret"][*] ne "YOUR-SECRET"))
   ```

4. Send the header from your client: `X-api-secret: YOUR-SECRET`.

This also closes the back door: once `APP_URL` is your domain, a request to Cloud's default `*.laravel.cloud` address, which would skip Cloudflare, gets a `400` instead of an answer.

Cloudflare's block page is HTML, and the app can't change it. If a client gets HTML back, the request was stopped there and never reached Ulan. Errors that Ulan produces are JSON. The one exception is a malformed request, such as a header with a control character, which the HTTP layer can reject with an empty `400` before Ulan sees it.

## Use it from a phone

[docs/ios-shortcut.md](docs/ios-shortcut.md) builds an iOS Shortcut that sends your current location and shows the answer as a notification. It works with or without the secret.

## API

`GET /api/status`

| Parameter | Required | Meaning |
| --- | --- | --- |
| `lat` | yes | Latitude, from -90 to 90. |
| `lon` | yes | Longitude, from -180 to 180. |
| `radius` | no | Kilometres around the point to look for named municipalities. 1 to 50, default 15. A value outside the range falls back to 15. |

The response has a `level`, a ready-to-show `summary`, the municipalities involved with their distance and time window, any covering Thunderstorm Watch, and the time the answer was worked out. Times are Philippine time with a `+08:00` offset.

| `level` | Meaning |
| --- | --- |
| `raining` | Rain is being experienced in the municipality you are in. |
| `imminent` | Rain is expected in the municipality you are in. |
| `nearby` | An advisory names a municipality within the radius, but not yours. |
| `watch` | Only a Thunderstorm Watch applies. |
| `clear` | Nothing applies. |

Errors are JSON: `400` for bad input with the field errors, `502` when PAGASA can't be reached or its page can't be read, and `404` or `405` for anything else.

How it decides: an advisory counts for as long as its longest statement, normally two hours from its issue time. For each municipality, only the newest advisory that names it counts. Distances are measured to municipal boundaries, not centres, so a position right on a border can count for both municipalities.

## Coverage

Ulan currently covers **Leyte, Southern Leyte and the four Camotes municipalities of Cebu**, and reads PAGASA's **Visayas** page. Outside that area, advisories for other places are ignored, so you will see `clear` or `watch` even in a storm.

To cover somewhere else:

1. Edit `PROVINCES` and `EXTRA_MUNICIPALITIES` at the top of `scripts/build-municipalities.mjs`, then run `node scripts/build-municipalities.mjs` (Node 18 or newer). This rewrites `data/municipalities.json`.
2. If the area is outside the Visayas, change the page address in `src/pagasa.rs` to the matching PAGASA regional page. PAGASA has one per region. I have only checked the Visayas page, and the others may be laid out differently.

## Data

`data/municipalities.json` holds municipality boundaries, simplified, keyed to PSGC codes.

- Boundaries: [geoBoundaries](https://www.geoboundaries.org) PHL ADM2 and ADM3 (2020 release), CC BY 3.0 IGO.
- Names and codes: PSGC via the [psgc.gitlab.io](https://psgc.gitlab.io) mirror.

The 2020 boundaries won't show municipalities created since. Thunderstorm text comes from [PAGASA](https://www.pagasa.dost.gov.ph).

## License

MIT. See [LICENSE.md](LICENSE.md).
