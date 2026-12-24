import { handleApi } from '@/server/api';

export const dynamic = 'force-dynamic';
/** Long reports. */
export const maxDuration = 300;

export {
  handleApi as DELETE,
  handleApi as GET,
  handleApi as HEAD,
  handleApi as OPTIONS,
  handleApi as PATCH,
  handleApi as POST,
  handleApi as PUT,
};
