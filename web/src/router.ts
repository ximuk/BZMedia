import { useEffect, useState } from 'react';

export function currentHash(): string {
  const raw = window.location.hash.replace(/^#/, '') || '/';
  return raw.startsWith('/') ? raw : '/' + raw;
}

export function navigate(path: string) {
  const next = path.startsWith('#') ? path : '#' + path;
  if (window.location.hash === next) return;
  window.location.hash = next;
}

export function useRoute(): string {
  const [route, setRoute] = useState(currentHash);
  useEffect(() => {
    const onChange = () => setRoute(currentHash());
    window.addEventListener('hashchange', onChange);
    return () => window.removeEventListener('hashchange', onChange);
  }, []);
  return route;
}

export function parseRoute(route: string): { path: string; params: Record<string, string>; query: URLSearchParams } {
  const [pathPart, queryPart = ''] = route.split('?');
  const segments = pathPart.split('/').filter(Boolean);
  const params: Record<string, string> = {};
  let path = '/' + segments.join('/');
  if (segments[0] === 'library' && segments[1]) { params.libraryId = segments[1]; path = '/library/:id'; }
  else if (segments[0] === 'item' && segments[1]) { params.itemId = segments[1]; path = '/item/:id'; }
  else if (segments[0] === 'watch' && segments[1]) { params.itemId = segments[1]; path = '/watch/:id'; }
  else if (segments[0] === 'admin' && segments[1]) { params.section = segments[1]; path = '/admin/:section'; }
  return { path, params, query: new URLSearchParams(queryPart) };
}
