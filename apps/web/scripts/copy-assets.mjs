// Copies files that must be served as they are (map worker, fonts for PDF export) out of
// node_modules, so that nothing is loaded from another host.
import { copyFileSync, mkdirSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const target = join(dirname(fileURLToPath(import.meta.url)), '..', 'public', 'vendor');
const maplibre = dirname(require.resolve('maplibre-gl/dist/maplibre-gl.css'));

const files = {
  'maplibre-gl-worker.mjs': join(maplibre, 'maplibre-gl-worker.mjs'),
  'Roboto_400Regular.ttf':
    require.resolve('@expo-google-fonts/roboto/400Regular/Roboto_400Regular.ttf'),
  'Roboto_700Bold.ttf': require.resolve('@expo-google-fonts/roboto/700Bold/Roboto_700Bold.ttf'),
};

mkdirSync(target, { recursive: true });
for (const [name, source] of Object.entries(files)) {
  copyFileSync(source, join(target, name));
}
