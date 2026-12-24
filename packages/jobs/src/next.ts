import { serve } from 'inngest/next';
import { functions, inngest } from './index';

/** For `app/api/inngest/route.ts`: `export { GET, POST, PUT } from '@fleet/jobs/next'`. */
export const { GET, POST, PUT } = serve({ client: inngest, functions });
