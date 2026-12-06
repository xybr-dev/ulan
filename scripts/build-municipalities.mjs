// Joins geoBoundaries ADM3 polygons to PSGC municipalities and writes data/municipalities.json.
// Usage: node scripts/build-municipalities.mjs [cache-dir]
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const cache = process.argv[2] ?? path.join(root, 'target', 'geo-cache');
const out = path.join(root, 'data', 'municipalities.json');

const GEOBOUNDARIES = (level) => `https://www.geoboundaries.org/api/current/gbOpen/PHL/${level}/`;
const PSGC = 'https://psgc.gitlab.io/api';
const SIMPLIFY_DEGREES = 0.0005;
const PRECISION = 1e5;
const PROVINCES = new Set(['Leyte', 'Southern Leyte']);
const EXTRA_MUNICIPALITIES = new Set(['cebu|pilar', 'cebu|poro', 'cebu|sanfrancisco', 'cebu|tudela']);

// geoBoundaries (2020) names that PSGC has since renamed, as `province|municipality`.
const ALIASES = {
    'bohol|pitogo': 'bohol|presidentcarlospgarcia',
    'bohol|prescarlospgarcia': 'bohol|presidentcarlospgarcia',
    'cebu|pinamungahan': 'cebu|pinamungajan',
};

const normalize = (name) =>
    name
        .normalize('NFD')
        .replace(/[̀-ͯ]/g, '')
        .toLowerCase()
        .replace(/\(.*?\)/g, '')
        .replace(/\bcity of\b/g, '')
        .replace(/\bcity\b/g, '')
        .replace(/\bsta\.?\s/g, 'santa ')
        .replace(/\bsto\.?\s/g, 'santo ')
        .replace(/[^a-z0-9]/g, '');

async function cached(name, url) {
    const file = path.join(cache, name);
    if (!fs.existsSync(file)) {
        fs.mkdirSync(cache, { recursive: true });
        const response = await fetch(url);
        if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
        fs.writeFileSync(file, Buffer.from(await response.arrayBuffer()));
    }
    return JSON.parse(fs.readFileSync(file, 'utf8'));
}

async function geoLevel(level) {
    const meta = await cached(`${level}-meta.json`, GEOBOUNDARIES(level));
    return (await cached(`${level}.geojson`, meta.simplifiedGeometryGeoJSON)).features;
}

const polygons = (geometry) => (geometry.type === 'Polygon' ? [geometry.coordinates] : geometry.coordinates);

function ringContains([x, y], ring) {
    let inside = false;
    for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
        const [xi, yi] = ring[i];
        const [xj, yj] = ring[j];
        if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
    }
    return inside;
}

const contains = (point, geometry) =>
    polygons(geometry).some(([outer, ...holes]) => ringContains(point, outer) && !holes.some((hole) => ringContains(point, hole)));

function centroidOfLargest(geometry) {
    let best = null;
    for (const [ring] of polygons(geometry)) {
        let area = 0;
        let cx = 0;
        let cy = 0;
        for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
            const cross = ring[j][0] * ring[i][1] - ring[i][0] * ring[j][1];
            area += cross;
            cx += (ring[j][0] + ring[i][0]) * cross;
            cy += (ring[j][1] + ring[i][1]) * cross;
        }
        area /= 2;
        if (!best || Math.abs(area) > Math.abs(best.area)) best = { area, point: [cx / (6 * area), cy / (6 * area)] };
    }
    return best.point;
}

function interiorPoint(geometry) {
    const centroid = centroidOfLargest(geometry);
    return contains(centroid, geometry) ? centroid : polygons(geometry)[0][0][0];
}

function nearestProvince(point, provinces) {
    let best = null;
    for (const province of provinces) {
        for (const [ring] of polygons(province.geometry)) {
            for (const [x, y] of ring) {
                const distance = (x - point[0]) ** 2 + (y - point[1]) ** 2;
                if (!best || distance < best.distance) best = { distance, province };
            }
        }
    }
    return best.province;
}

function simplifyRing(ring, tolerance) {
    const keep = new Array(ring.length).fill(false);
    keep[0] = keep[ring.length - 1] = true;
    const stack = [[0, ring.length - 1]];
    while (stack.length) {
        const [first, last] = stack.pop();
        let worst = 0;
        let index = -1;
        const [ax, ay] = ring[first];
        const [bx, by] = ring[last];
        const length = Math.hypot(bx - ax, by - ay) || 1e-12;
        for (let i = first + 1; i < last; i++) {
            const distance = Math.abs((bx - ax) * (ay - ring[i][1]) - (ax - ring[i][0]) * (by - ay)) / length;
            if (distance > worst) [worst, index] = [distance, i];
        }
        if (worst > tolerance) {
            keep[index] = true;
            stack.push([first, index], [index, last]);
        }
    }
    const kept = ring.filter((_, i) => keep[i]);
    return kept.length >= 4 ? kept : ring;
}

const quantize = (ring) => ring.map(([x, y]) => [Math.round(x * PRECISION) / PRECISION, Math.round(y * PRECISION) / PRECISION]);

const [adm3, adm2, provinceList, municipalityList] = await Promise.all([
    geoLevel('ADM3'),
    geoLevel('ADM2'),
    cached('psgc-provinces.json', `${PSGC}/provinces.json`),
    cached('psgc-cities-municipalities.json', `${PSGC}/cities-municipalities.json`),
]);

const provinceNames = new Map(provinceList.map((province) => [province.code, province.name]));
const scopedProvinces = new Set([...PROVINCES].map(normalize));
const isScoped = (key) => scopedProvinces.has(key.split('|')[0]) || EXTRA_MUNICIPALITIES.has(key);
const psgc = new Map();
for (const municipality of municipalityList) {
    const province = municipality.provinceCode ? provinceNames.get(municipality.provinceCode) : null;
    if (!province) continue;
    psgc.set(`${normalize(province)}|${normalize(municipality.name)}`, { province, municipality });
}

const records = new Map();
const unmatched = [];
for (const feature of adm3) {
    const point = interiorPoint(feature.geometry);
    const host = adm2.find((province) => contains(point, province.geometry)) ?? nearestProvince(point, adm2);
    let key = `${normalize(host.properties.shapeName)}|${normalize(feature.properties.shapeName)}`;
    key = ALIASES[key] ?? key;
    if (!isScoped(key)) continue;

    const match = psgc.get(key);
    if (!match) {
        unmatched.push(`${feature.properties.shapeName} @ ${host.properties.shapeName}`);
        continue;
    }
    if (records.has(key)) {
        unmatched.push(`duplicate ${key}`);
        continue;
    }

    const [lon, lat] = centroidOfLargest(feature.geometry);
    records.set(key, {
        psgc: match.municipality.code,
        province: match.province,
        name: match.municipality.name,
        key,
        lat: Math.round(lat * PRECISION) / PRECISION,
        lon: Math.round(lon * PRECISION) / PRECISION,
        polygons: polygons(feature.geometry).map(([outer, ...holes]) =>
            [outer, ...holes].map((ring) => quantize(simplifyRing(ring, SIMPLIFY_DEGREES)).flat()),
        ),
    });
}

const missing = [...psgc.entries()].filter(([key]) => isScoped(key) && !records.has(key)).map(([, { province, municipality }]) => `${municipality.name} (${province})`);

fs.mkdirSync(path.dirname(out), { recursive: true });
fs.writeFileSync(out, JSON.stringify([...records.values()].sort((a, b) => a.psgc.localeCompare(b.psgc))));

console.log(`wrote ${records.size} municipalities to ${path.relative(root, out)} (${(fs.statSync(out).size / 1e6).toFixed(2)} MB)`);
console.log(`geometry without a PSGC match (${unmatched.length}): ${unmatched.join('; ')}`);
console.log(`PSGC without geometry (${missing.length}): ${missing.join('; ')}`);
