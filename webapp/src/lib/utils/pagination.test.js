import { describe, it, expect } from 'vitest';
import { buildPageUrl } from './pagination.js';

describe('pagination Utility', () => {
  it('buildPageUrl sets sayfa param for page > 1 and strips it for page 1', () => {
    expect(buildPageUrl('https://kepce.org/bildirimler?tab=okunmamis', 3)).toBe(
      '/bildirimler?tab=okunmamis&sayfa=3'
    );
    expect(buildPageUrl('https://kepce.org/bildirimler?tab=okunmamis&sayfa=3', 1)).toBe(
      '/bildirimler?tab=okunmamis'
    );
    expect(buildPageUrl('https://kepce.org/bildirimler?sayfa=2', 1)).toBe('/bildirimler');
  });
});
