/** Keep installer names tied to the actual package, Tauri and Rust app versions. */
import { readFileSync } from 'node:fs';
const config = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'));
const pkg = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8'));
const cargo = readFileSync(new URL('../src-tauri/Cargo.toml', import.meta.url), 'utf8');
const rustVersion = cargo.match(/^\[package\]([\s\S]*?)(?=^\[|$(?![\s\S]))/m)?.[1]?.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
const version = config.version;
if (typeof version !== 'string' || !/^\d+\.\d+\.\d+(?:-[0-9A-Za-z]+(?:[.-][0-9A-Za-z]+)*)?$/.test(version)) throw new Error('Unsupported release version in tauri.conf.json');
if (pkg.version !== version || rustVersion !== version) throw new Error(`Release version mismatch: Tauri=${version}, package=${pkg.version}, Rust=${rustVersion}`);
if (typeof config.productName !== 'string' || !config.productName.trim() || /[\\/\r\n]/.test(config.productName)) throw new Error('Invalid product name');
const release = { version, productName: config.productName, bundleName: `${config.productName}_${version}_x64`, setupFilename: `StemPilot-AI-Studio-v${version}-Setup.exe`, msiFilename: `StemPilot-AI-Studio-v${version}.msi` };
if (process.argv[2] === '--json') console.log(JSON.stringify(release));
else if (process.argv[2] === '--bundle') console.log(release.bundleName);
else if (process.argv.length === 2) console.log(version);
else throw new Error('Usage: node scripts/release-version.mjs [--json|--bundle]');
