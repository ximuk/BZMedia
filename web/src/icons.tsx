import type { SVGProps } from 'react';

export const MARK = 'M22 184 C 58 126, 98 140, 122 96 C 146 52, 184 36, 232 28 C 216 76, 188 112, 146 138 C 176 130, 206 140, 232 162 C 178 180, 134 174, 104 146 C 80 180, 50 198, 22 184 Z M 208 62 C 198 60, 188 62, 180 66 L 208 62 Z';
export const ORNAMENT = 'M18 186 C 54 126, 96 140, 120 96 C 144 52, 186 34, 238 24 C 220 78, 190 116, 146 142 C 178 134, 210 144, 238 168 C 180 188, 134 180, 102 150 C 78 184, 48 202, 18 186 Z';

export function MarkIcon({ size = 22, ...props }: { size?: number } & SVGProps<SVGSVGElement>) {
  return (
    <svg width={size} height={size} viewBox="0 0 256 256" fill="currentColor" aria-hidden="true" {...props}>
      <path fillRule="evenodd" d={MARK} />
    </svg>
  );
}

export function OrnamentIcon({ size = 40, ...props }: { size?: number } & SVGProps<SVGSVGElement>) {
  return (
    <svg width={size} height={size} viewBox="0 0 256 256" fill="currentColor" aria-hidden="true" {...props}>
      <path d={ORNAMENT} />
    </svg>
  );
}

const base = { width: 18, height: 18, viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', strokeWidth: 1.7, strokeLinecap: 'round' as const, strokeLinejoin: 'round' as const, 'aria-hidden': true };

export const IHome = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><path d="m3 10 9-7 9 7v10a1 1 0 0 1-1 1h-5v-7H9v7H4a1 1 0 0 1-1-1Z" /></svg>;
export const IStar = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><path d="m12 3 2.8 5.7 6.2.9-4.5 4.4 1.1 6.2-5.6-3-5.6 3 1.1-6.2L3 9.6l6.2-.9Z" /></svg>;
export const IHistory = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><path d="M3 12a9 9 0 1 0 3-6.7M3 4v5h5M12 7v5l3 2" /></svg>;
export const ISearch = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><circle cx="10.5" cy="10.5" r="6.5" /><path d="m15.5 15.5 5 5" /></svg>;
export const IRefresh = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7" /></svg>;
export const IPlay = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><path d="m8 5 11 7-11 7V5Z" fill="currentColor" stroke="none" /></svg>;
export const IGrid = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><rect x="3" y="3" width="7" height="7" rx="1" /><rect x="14" y="3" width="7" height="7" rx="1" /><rect x="3" y="14" width="7" height="7" rx="1" /><rect x="14" y="14" width="7" height="7" rx="1" /></svg>;
export const IUsers = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><circle cx="9" cy="8" r="3.2" /><path d="M3 20a6 6 0 0 1 12 0M16 5.2a3 3 0 0 1 0 5.6M18 20a5.5 5.5 0 0 0-2-4.3" /></svg>;
export const IList = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><path d="M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01" /></svg>;
export const ISettings = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><circle cx="12" cy="12" r="3" /><path d="M19.4 15a1.6 1.6 0 0 0 .3 1.8l.1.1-2 2-.1-.1a1.6 1.6 0 0 0-1.8-.3 1.6 1.6 0 0 0-1 1.5V21h-3v-.1a1.6 1.6 0 0 0-1-1.5 1.6 1.6 0 0 0-1.8.3l-.1.1-2-2 .1-.1a1.6 1.6 0 0 0 .3-1.8 1.6 1.6 0 0 0-1.5-1H3v-3h.1a1.6 1.6 0 0 0 1.5-1 1.6 1.6 0 0 0-.3-1.8l-.1-.1 2-2 .1.1a1.6 1.6 0 0 0 1.8.3H9a1.6 1.6 0 0 0 1-1.5V3h3v.1a1.6 1.6 0 0 0 1 1.5 1.6 1.6 0 0 0 1.8-.3l.1-.1 2 2-.1.1a1.6 1.6 0 0 0-.3 1.8V9a1.6 1.6 0 0 0 1.5 1H21v3h-.1a1.6 1.6 0 0 0-1.5 1Z" /></svg>;
export const IActivity = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><path d="M3 12h4l3-8 4 16 3-8h4" /></svg>;
export const IHeart = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><path d="M12 20s-7-4.4-7-10a4 4 0 0 1 7-2.6A4 4 0 0 1 19 10c0 5.6-7 10-7 10Z" /></svg>;
export const IPlus = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><path d="M12 5v14M5 12h14" /></svg>;
export const ITrash = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13" /></svg>;
export const IEdit = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><path d="M4 20h4L20 8l-4-4L4 16Z" /></svg>;
export const IClose = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><path d="M5 5l14 14M19 5 5 19" /></svg>;
export const ILogout = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><path d="M10 4H5v16h5M14 8l4 4-4 4M18 12H9" /></svg>;
export const IFolder = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><path d="M3 6h6l2 2h10v11H3Z" /></svg>;
export const ICheck = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><path d="m5 12 4 4 10-10" /></svg>;
export const IPlugin = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><path d="M10 3v3a2 2 0 1 0 4 0V3h4v4a2 2 0 1 0 0 4h-4v4a2 2 0 1 1-4 0v-4H6a2 2 0 1 1 0-4h4Z" /></svg>;
export const IBell = (p: SVGProps<SVGSVGElement>) => <svg {...base} {...p}><path d="M18 9a6 6 0 1 0-12 0c0 5-2 6-2 6h16s-2-1-2-6M10 20a2 2 0 0 0 4 0" /></svg>;
