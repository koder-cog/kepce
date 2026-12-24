import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, fireEvent } from '@testing-library/svelte';
import SidebarIsland from './SidebarIsland.svelte';

describe('SidebarIsland Component', () => {
  const sampleNav = [
    {
      id: 'kategori1',
      title: 'Kategori 1',
      links: [
        { href: '/test/link1', label: 'Link 1' },
        { href: '/test/link2', label: 'Link 2' }
      ]
    }
  ];

  beforeEach(() => {
    localStorage.clear();
    if (!Element.prototype.animate) {
      Element.prototype.animate = () => ({
        cancel: () => {},
        finish: () => {},
        pause: () => {},
        play: () => {},
        addEventListener: () => {},
        removeEventListener: () => {}
      });
    }
    window.matchMedia = vi.fn().mockImplementation((query) => ({
      matches: false,
      media: query,
      onchange: null,
      addListener: vi.fn(),
      removeListener: vi.fn(),
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      dispatchEvent: vi.fn()
    }));
  });

  afterEach(() => {
    localStorage.clear();
  });

  it('varsayılan olarak açık (isCollapsed=false) başlar', () => {
    const { container } = render(SidebarIsland, {
      navConfig: sampleNav,
      title: 'Test Menüsü',
      currentPath: '/test/link1'
    });

    const aside = container.querySelector('.sidebar-island');
    expect(aside).toBeTruthy();
    expect(aside.classList.contains('sidebar-island--collapsed')).toBe(false);

    const toggleBtn = container.querySelector('.sidebar-island__toggle-btn');
    expect(toggleBtn).toBeTruthy();
    expect(toggleBtn.getAttribute('aria-expanded')).toBe('true');
    expect(toggleBtn.getAttribute('aria-label')).toBe('Yan menüyü daralt');
  });

  it('morph butonuna tıklandığında menü küçülür ve localStorage kaydedilir', async () => {
    const { container } = render(SidebarIsland, {
      navConfig: sampleNav,
      title: 'Test Menüsü',
      currentPath: '/test/link1'
    });

    const toggleBtn = container.querySelector('.sidebar-island__toggle-btn');
    await fireEvent.click(toggleBtn);

    const aside = container.querySelector('.sidebar-island');
    expect(aside.classList.contains('sidebar-island--collapsed')).toBe(true);
    expect(toggleBtn.getAttribute('aria-expanded')).toBe('false');
    expect(toggleBtn.getAttribute('aria-label')).toBe('Yan menüyü genişlet');
    expect(localStorage.getItem('kepce_sidebar_collapsed')).toBe('true');

    // Tekrar tıklandığında açılır
    await fireEvent.click(toggleBtn);
    expect(aside.classList.contains('sidebar-island--collapsed')).toBe(false);
    expect(toggleBtn.getAttribute('aria-expanded')).toBe('true');
    expect(toggleBtn.getAttribute('aria-label')).toBe('Yan menüyü daralt');
    expect(localStorage.getItem('kepce_sidebar_collapsed')).toBe('false');
  });

  it('klavye kısayolu ([) menüyü daraltıp genişletir', async () => {
    const { container } = render(SidebarIsland, {
      navConfig: sampleNav,
      title: 'Test Menüsü',
      currentPath: '/test/link1'
    });

    const aside = container.querySelector('.sidebar-island');
    expect(aside.classList.contains('sidebar-island--collapsed')).toBe(false);

    // [ tuşuna bas
    await fireEvent.keyDown(window, { key: '[' });
    expect(aside.classList.contains('sidebar-island--collapsed')).toBe(true);

    // Tekrar [ tuşuna bas
    await fireEvent.keyDown(window, { key: '[' });
    expect(aside.classList.contains('sidebar-island--collapsed')).toBe(false);
  });

  it('url parametresi kullanan isActive fonksiyonunu mobil Dropdown içinde hata vermeden çalıştırır', () => {
    const navWithQueryCheck = [
      {
        id: 'denetim',
        title: 'Denetim',
        links: [
          {
            href: '/moderasyon/denetim/sikayetler?tip=icerik',
            label: 'İçerik şikayetleri',
            isActive: (path, url) =>
              path.includes('/denetim/sikayetler') &&
              (!url.searchParams.get('tip') || url.searchParams.get('tip') === 'icerik')
          },
          {
            href: '/moderasyon/denetim/sikayetler?tip=hata',
            label: 'Hata bildirimleri',
            isActive: (path, url) =>
              path.includes('/denetim/sikayetler') && url.searchParams.get('tip') === 'hata'
          }
        ]
      }
    ];

    const { container } = render(SidebarIsland, {
      navConfig: navWithQueryCheck,
      title: 'Yönetim Paneli',
      currentPath: '/moderasyon/denetim/sikayetler'
    });

    const dropdownLabel = container.querySelector('.sidebar-mobile-nav .dropdown__label');
    expect(dropdownLabel?.textContent?.trim()).toBe('İçerik şikayetleri');
  });
});
