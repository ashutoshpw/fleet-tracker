import { LoginPage } from '@/features/login/LoginPage';

export default async function Page({
  searchParams,
}: {
  searchParams: Promise<{ error?: string | string[] }>;
}) {
  // Reading the query also makes this page render for each request, so that setting the variable
  // does not need a new build.
  const { error } = await searchParams;
  return (
    <LoginPage
      googleEnabled={Boolean(process.env.W3DEV_AUTH_CLIENT_ID)}
      signInError={typeof error === 'string' ? error : undefined}
    />
  );
}
