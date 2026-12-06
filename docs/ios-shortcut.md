# iOS Shortcut

A Shortcut that asks Ulan whether thunderstorms are near you and shows the answer as a short notification.

These steps use `ulan.example.com`. Replace it with the address of your own deployment, as set up in the [README](../README.md). The `X-api-secret` header is optional: send it only if you protected your domain with a secret, and leave it out otherwise.

The steps follow how Shortcuts works as I know it. They have not been tried on a device, so expect small differences in action names and menus.

## Check the endpoint first

```sh
curl "https://ulan.example.com/api/status?lat=10.5487&lon=124.797"

# with a secret
curl -H "X-api-secret: <secret>" "https://ulan.example.com/api/status?lat=10.5487&lon=124.797"
```

You should get JSON like this, in Philippine time:

```json
{
  "level": "nearby",
  "summary": "Rain now in Hilongos (9 km away), may persist until 3:52 PM.",
  "expected": [],
  "experienced": [{ "name": "Hilongos", "distance_km": 9.0, "window": { "from": "2026-12-06T13:52:00+08:00", "to": "2026-12-06T15:52:00+08:00" } }],
  "watch": { "issued_at": "2026-12-06T10:00:00+08:00", "until": "2026-12-06T22:00:00+08:00" },
  "radius_km": 15.0,
  "as_of": "2026-12-06T14:00:00+08:00"
}
```

`level` is one of `raining`, `imminent`, `nearby`, `watch` or `clear`. `clear` does not guarantee dry weather. A `502` means PAGASA was unreachable or changed its page.

## The Shortcut

Create a new Shortcut named "Ulan" with these actions, in order:

1. **Get Current Location**
2. **Get Details of Locations**, set to **Latitude** on the result of step 1
3. **Get Details of Locations**, set to **Longitude** on the result of step 1
4. **Text**: `https://ulan.example.com/api/status?lat=` then the Latitude variable, `&lon=` then the Longitude variable
5. **Get Contents of URL** with the Text from step 4
   - Show More, Method **GET**
   - Headers: `X-api-secret` = your secret (only if you set one up)
6. **Get Dictionary Value** for `summary` from the result of step 5
7. **Get Dictionary Value** for `level` from the result of step 5
8. **Show Notification** with the summary from step 6

That is the on-demand version. Put it on the Home Screen or the Action Button.

### Only notify when something is near

For scheduled runs, wrap step 8 so a quiet answer shows nothing:

- **If** `level` **is not** `clear`
  - **If** `level` **is not** `watch`
    - **Show Notification** with the summary
  - **End If**
- **End If**

A Watch covers most of the day, so notifying on it would repeat every run. Leave the inner **If** out if you want that.

## Scheduling

iOS cannot repeat an automation every 30 minutes. A **Time of Day** automation runs once a day, or on a daily, weekly or monthly repeat. For a regular check:

1. Shortcuts, Automation, **New Automation**, **Time of Day**, set a time, **Daily**.
2. Choose **Run Shortcut**, then "Ulan".
3. Set **Run Immediately** so it does not ask first.
4. Repeat for each time you want, for example 6 AM, 10 AM, 1 PM, 4 PM and 7 PM.

Other triggers that fit: **Leave** or **Arrive** at a place, or when a **Focus** turns on, such as a work or commute Focus.

For checks every 30 to 60 minutes, or for a push when a storm appears, the server would have to send the notification itself. That means a scheduled task in Ulan plus a push service. It does not exist yet.

## Things to check on the device

- **Location in the background.** Allow Shortcuts location access **Always** (Settings, Privacy and Security, Location Services, Shortcuts), or automations may not get a position.
- **Decimal format.** If your region writes decimals with a comma, the Text would read `lat=10,55` and the server answers `400`. Run it once and open the URL in the **Get Contents of URL** result to see what was sent.
- **Precision.** Shortcuts may round coordinates. A few decimals (about 100 m) is plenty.
- **Notification length.** The summary is one line of roughly 60 to 100 characters. If iOS still truncates it on the lock screen, put the summary in the notification title.

## Trips

The endpoint answers for one point. To check a trip, run steps 4 to 8 once for the origin and once for the destination, or loop **Repeat with Each** over a list of `lat,lon` pairs for your usual route. Keep in mind that an advisory only looks about two hours ahead.
