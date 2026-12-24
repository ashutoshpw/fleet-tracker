import { LoaderCircleIcon } from 'lucide-react';

export const Loader = () => (
  <div role="status" className="grid h-full min-h-32 w-full place-content-center">
    <LoaderCircleIcon className="size-6 animate-spin text-muted-foreground" aria-hidden />
  </div>
);
