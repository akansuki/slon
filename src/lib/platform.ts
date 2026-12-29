/**
 * What differs between the desktops Slon runs on: the shortcut modifier and the names of
 * the system stores. Pure functions of the platform, so every variant is testable anywhere.
 */
export type Platform = 'mac' | 'windows' | 'other';

/** From `navigator.platform`: known at once, unlike the build info, which arrives later. */
export function platformOf(name: string): Platform {
  if (/^mac/i.test(name)) return 'mac';
  if (/^win/i.test(name)) return 'windows';
  return 'other';
}

export const platform: Platform = platformOf(globalThis.navigator?.platform ?? '');

/**
 * Is the shortcut modifier down? On a Mac only Command counts: Ctrl+A, Ctrl+H, Ctrl+T and
 * others are the system's own text-editing keys there and must keep working in the editor.
 */
export function isMod(e: Pick<KeyboardEvent, 'ctrlKey' | 'metaKey'>, on: Platform = platform): boolean {
  return on === 'mac' ? e.metaKey : e.ctrlKey || e.metaKey;
}

/** The query history key. Command+H hides the app on a Mac; Command+Y is what browsers use. */
export function historyKey(on: Platform = platform): string {
  return on === 'mac' ? 'y' : 'h';
}

/** How a shortcut is written: "Mod+Shift+C" is "Ctrl+Shift+C", or "⇧⌘C" on a Mac. */
export function shortcut(keys: string, on: Platform = platform): string {
  if (on !== 'mac') return keys.replace('Mod', 'Ctrl');
  const parts = keys.split('+');
  const key = parts.pop()!;
  return `${parts.includes('Shift') ? '⇧' : ''}${parts.includes('Mod') ? '⌘' : ''}${key}`;
}

/** Where remembered passwords go. */
export function passwordStore(on: Platform = platform): string {
  return { mac: 'the macOS Keychain', windows: 'the Windows Credential Manager', other: 'the system keyring' }[on];
}

/** Where trusted CAs come from when no file is given. */
export function certificateStore(on: Platform = platform): string {
  return { mac: 'the macOS Keychain', windows: 'the Windows certificate store', other: "the system's CA store" }[on];
}
