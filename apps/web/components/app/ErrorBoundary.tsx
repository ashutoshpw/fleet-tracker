'use client';

import { Component, type ErrorInfo, type ReactNode } from 'react';
import { Button } from '@/components/ui/button';

interface State {
  error: Error | null;
}

/** Shows what went wrong in place of an empty page. Works without the other providers. */
export class ErrorBoundary extends Component<{ children: ReactNode }, State> {
  override state: State = { error: null };

  static getDerivedStateFromError(error: unknown): State {
    return { error: error instanceof Error ? error : new Error(String(error)) };
  }

  override componentDidCatch(error: unknown, info: ErrorInfo): void {
    console.error(error, info.componentStack);
  }

  override render() {
    const { error } = this.state;
    if (!error) {
      return this.props.children;
    }
    return (
      <div role="alert" className="mx-auto flex h-full max-w-2xl flex-col justify-center gap-4 p-6">
        <h1 className="text-lg font-semibold">Something went wrong</h1>
        <pre className="max-h-80 overflow-auto rounded-md bg-muted p-3 font-mono text-xs whitespace-pre-wrap">
          {error.stack ?? error.message}
        </pre>
        <Button className="self-start" onClick={() => window.location.reload()}>
          Reload
        </Button>
      </div>
    );
  }
}
