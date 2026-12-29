import { describe, expect, it } from 'vitest';
import { certificateStore, historyKey, isMod, passwordStore, platformOf, shortcut } from './platform';

const ctrl = { ctrlKey: true, metaKey: false };
const cmd = { ctrlKey: false, metaKey: true };

describe('platformOf', () => {
  it('reads what the web views report', () => {
    expect(platformOf('MacIntel')).toBe('mac'); // Apple Silicon says this too
    expect(platformOf('Win32')).toBe('windows');
    expect(platformOf('Linux x86_64')).toBe('other');
    expect(platformOf('')).toBe('other');
  });
});

describe('isMod', () => {
  it('is Command alone on a Mac, so Ctrl keeps its text-editing meaning', () => {
    expect(isMod(cmd, 'mac')).toBe(true);
    expect(isMod(ctrl, 'mac')).toBe(false);
  });
  it('is Ctrl elsewhere', () => {
    expect(isMod(ctrl, 'windows')).toBe(true);
    expect(isMod(ctrl, 'other')).toBe(true);
    expect(isMod({ ctrlKey: false, metaKey: false }, 'windows')).toBe(false);
  });
});

describe('shortcut', () => {
  it('is written the way each system writes it', () => {
    expect(shortcut('Mod+W', 'windows')).toBe('Ctrl+W');
    expect(shortcut('Mod+Shift+C', 'other')).toBe('Ctrl+Shift+C');
    expect(shortcut('Mod+W', 'mac')).toBe('⌘W');
    expect(shortcut('Mod+Shift+C', 'mac')).toBe('⇧⌘C');
    expect(shortcut('Mod+Enter', 'mac')).toBe('⌘Enter');
  });
  it('does not put history on the key that hides a Mac app', () => {
    expect(historyKey('mac')).toBe('y');
    expect(historyKey('windows')).toBe('h');
  });
});

describe('system stores', () => {
  it('names the one the person actually has', () => {
    expect(passwordStore('windows')).toBe('the Windows Credential Manager');
    expect(passwordStore('mac')).toBe('the macOS Keychain');
    expect(certificateStore('windows')).toBe('the Windows certificate store');
    expect(certificateStore('mac')).toBe('the macOS Keychain');
  });
});
