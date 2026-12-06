# Ulan

Rain and thunderstorm status for an iOS Shortcut, built on [Laravel for Rust](https://laravel.com/rust/docs). It reads DOST-PAGASA thunderstorm advisories and watches and reports whether storms are near a given location.

## Data

`data/municipalities.json` holds Leyte, Southern Leyte and Camotes (Cebu) municipality boundaries, simplified, keyed to PSGC codes. Regenerate it with `node scripts/build-municipalities.mjs`.

- Boundaries: [geoBoundaries](https://www.geoboundaries.org) PHL ADM2 and ADM3 (2020 release), CC BY 3.0 IGO.
- Names and codes: PSGC via the [psgc.gitlab.io](https://psgc.gitlab.io) mirror.
