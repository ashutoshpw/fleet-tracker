import type { MetadataRoute } from 'next';

/** Lets people install Fleet on a phone or computer. */
export default function manifest(): MetadataRoute.Manifest {
  return {
    id: '/',
    name: 'Fleet',
    short_name: 'Fleet',
    description: 'Live tracking for vehicles, people and equipment.',
    start_url: '/',
    display: 'standalone',
    background_color: '#fafbfc',
    theme_color: '#1f5fa8',
    icons: [
      { src: '/icons/icon-192.png', sizes: '192x192', type: 'image/png' },
      { src: '/icons/icon-512.png', sizes: '512x512', type: 'image/png' },
      {
        src: '/icons/icon-maskable-512.png',
        sizes: '512x512',
        type: 'image/png',
        purpose: 'maskable',
      },
    ],
  };
}
