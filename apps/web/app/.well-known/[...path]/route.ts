import { wellKnown } from '@fleet/api';
import { config } from '@/server/api';

export const dynamic = 'force-dynamic';

/** Addresses that apps look for on the host itself, such as those of the built-in OpenID provider. */
export function GET(request: Request): Response {
  return wellKnown(new URL(request.url).pathname, config) ?? new Response(null, { status: 404 });
}
