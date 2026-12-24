import { connection } from 'next/server';
import { LoginPage } from '@/features/login/LoginPage';

export default async function Page() {
  // Read for each request, so that setting the variable does not need a new build.
  await connection();
  return <LoginPage googleEnabled={Boolean(process.env.W3DEV_AUTH_CLIENT_ID)} />;
}
