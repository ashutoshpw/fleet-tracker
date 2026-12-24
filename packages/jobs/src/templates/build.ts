/**
 * Copies Traccar's notification templates and the names of alarms into JSON files that can be bundled.
 * Run it again after an update of Traccar: bun build.ts <its templates folder> <folder with its translations>
 */
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const [templates, translations] = process.argv.slice(2);
if (!templates || !translations) throw new Error('Name the folders with the templates and the translations');

/** Traccar 6.18.1 cannot read this template, because a quotation mark is missing. */
const REPAIRS: Record<string, [string, string]> = {
  'ru/deviceFuelDrop': ['сброс топлива)', 'сброс топлива")'],
};
/** Sent by packages/api. */
const EXCLUDED = ['passwordReset'];

const write = (name: string, value: object) =>
  writeFileSync(new URL(name, import.meta.url), `${JSON.stringify(value, null, 1)}\n`);

const texts: Record<string, Record<string, string>> = {};
const root = join(templates, 'notifications');
for (const language of readdirSync(root).sort()) {
  texts[language] = {};
  for (const file of readdirSync(join(root, language)).sort()) {
    const name = file.replace(/\.vm$/, '');
    if (EXCLUDED.includes(name)) continue;
    const text = readFileSync(join(root, language, file), 'utf8');
    const repair = REPAIRS[`${language}/${name}`];
    texts[language][name] = repair ? text.replace(...repair) : text;
  }
}
write('templates.json', texts);

const alarms: Record<string, Record<string, string>> = {};
for (const file of readdirSync(translations).sort()) {
  const all = JSON.parse(readFileSync(join(translations, file), 'utf8')) as Record<string, string>;
  alarms[file.replace(/\.json$/, '')] = Object.fromEntries(Object.entries(all).filter(([key]) => key.startsWith('alarm')));
}
write('alarms.json', alarms);
