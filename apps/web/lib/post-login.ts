const key = 'postLogin';

/** Remembers the page that asked for a sign-in. */
export const rememberPostLogin = (path: string): void => {
  window.sessionStorage.setItem(key, path);
};

/** The page to open after signing in. Reading it also forgets it. */
export const takePostLogin = (): string => {
  const path = window.sessionStorage.getItem(key);
  window.sessionStorage.removeItem(key);
  return path && /^\/(?![/\\])/.test(path) ? path : '/';
};
