// The build command on Vercel. A production build first brings the database up to date. Preview builds
// leave it alone, because they may share it with production.
import { execFileSync } from 'node:child_process';

const run = (...args) => execFileSync('bun', args, { stdio: 'inherit' });

if (process.env.VERCEL_ENV === 'production') {
  if (process.env.DATABASE_URL_DIRECT || process.env.DATABASE_URL) {
    run('run', '--filter', '@fleet/db', 'migrate');
  } else {
    console.warn(
      'DATABASE_URL is not set. The API answers 503 until it is, and the database needs its migrations.',
    );
  }
}
run('run', 'build');
