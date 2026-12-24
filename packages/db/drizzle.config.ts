import { defineConfig } from 'drizzle-kit';

export default defineConfig({
  dialect: 'postgresql',
  schema: ['./src/schema/traccar.ts', './src/schema/links.ts', './src/schema/fleet.ts', './src/schema/tenants.ts'],
  out: './migrations',
});
