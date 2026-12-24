import type { Metadata, Viewport } from 'next';
import type { ReactNode } from 'react';
import { GeistMono } from 'geist/font/mono';
import { GeistSans } from 'geist/font/sans';
import { Providers } from '@/components/app/Providers';
import './globals.css';

export const metadata: Metadata = {
  title: 'Fleet',
  description: 'Live tracking for vehicles, people and equipment.',
};

export const viewport: Viewport = {
  width: 'device-width',
  initialScale: 1,
  themeColor: [
    { media: '(prefers-color-scheme: light)', color: '#fafbfc' },
    { media: '(prefers-color-scheme: dark)', color: '#101317' },
  ],
};

/** Runs before the first paint. ThemeController stores the value that was used last. */
const themeScript = `try{var d=localStorage.getItem('dark');if(d?d==='true':matchMedia('(prefers-color-scheme: dark)').matches)document.documentElement.classList.add('dark')}catch(e){}`;

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html
      lang="en"
      className={`${GeistSans.variable} ${GeistMono.variable}`}
      suppressHydrationWarning
    >
      <head>
        <script dangerouslySetInnerHTML={{ __html: themeScript }} />
      </head>
      <body>
        <div id="app" className="h-dvh">
          <Providers>{children}</Providers>
        </div>
      </body>
    </html>
  );
}
