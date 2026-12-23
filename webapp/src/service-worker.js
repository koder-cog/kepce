import { immutable, assets } from '$app/manifest';
import { version } from '$app/env';

const CACHE = `kepce-cache-${version}`;
const ASSETS = [...immutable, ...assets].map(({ path }) =>
  path.startsWith('/') ? path : `/${path}`
);
const PRIVATE_PATH_PREFIXES = [
  '/ben',
  '/ayarlar',
  '/bildirimler',
  '/moderasyon',
  '/giris',
  '/kayit',
  '/sifre-yenile'
];

function isPrivatePath(pathname) {
  return PRIVATE_PATH_PREFIXES.some(
    (prefix) => pathname === prefix || pathname.startsWith(`${prefix}/`)
  );
}

self.addEventListener('install', (event) => {
  async function addFilesToCache() {
    const cache = await caches.open(CACHE);
    await cache.addAll(ASSETS);
  }
  event.waitUntil(addFilesToCache());
  self.skipWaiting();
});

self.addEventListener('activate', (event) => {
  async function deleteOldCaches() {
    for (const key of await caches.keys()) {
      if (key !== CACHE) {
        await caches.delete(key);
      }
    }
    await self.clients.claim();
  }
  event.waitUntil(deleteOldCaches());
});

self.addEventListener('fetch', (event) => {
  if (event.request.method !== 'GET') return;

  const url = new URL(event.request.url);
  if (!url.protocol.startsWith('http')) return;

  // API isteklerini, dinamik backend sorgularını ve kullanıcı medyalarını SW ele almaz
  if (url.pathname.startsWith('/api/v1/') || url.pathname.startsWith('/static/avatars/')) {
    return;
  }

  // 1. Mevcut sürümün build & static dosyaları için: Cache-First (Hızlı & Çevrimdışı hazır)
  if (ASSETS.includes(url.pathname)) {
    event.respondWith(
      caches.open(CACHE).then(async (cache) => {
        const cached = await cache.match(event.request);
        if (cached) return cached;
        const response = await fetch(event.request);
        if (response.status === 200) {
          cache.put(event.request, response.clone());
        }
        return response;
      })
    );
    return;
  }

  // 2. HTML ve Sayfa İstekleri (Gezinmeler) için: Network-First (Her zaman en taze menü/HTML)
  if (event.request.mode === 'navigate' || event.request.destination === 'document') {
    if (isPrivatePath(url.pathname)) {
      return;
    }

    async function networkFirst() {
      const cache = await caches.open(CACHE);
      try {
        const response = await fetch(event.request);
        const cacheControl = (response.headers.get('cache-control') || '').toLowerCase();
        const isCacheable =
          response.status === 200 &&
          !cacheControl.includes('no-store') &&
          !cacheControl.includes('private');
        if (isCacheable) {
          cache.put(event.request, response.clone()).catch(() => {});
        }
        return response;
      } catch (err) {
        const cached = await cache.match(event.request);
        if (cached) return cached;
        throw err;
      }
    }

    event.respondWith(networkFirst());
    return;
  }
});

self.addEventListener('push', (event) => {
  let data = {
    title: 'Kepçe',
    body: 'Yeni bir menü bildirimi var.',
    icon: '/favicon.svg',
    badge: '/favicon.svg',
    tag: 'kepce-general',
    url: '/'
  };

  if (event.data) {
    try {
      const parsed = event.data.json();
      data = { ...data, ...parsed };
    } catch {
      data.body = event.data.text();
    }
  }

  const options = {
    body: data.body,
    icon: data.icon || '/favicon.svg',
    badge: data.badge || '/favicon.svg',
    tag: data.tag || 'kepce-meal',
    renotify: true,
    data: {
      url: data.url || '/'
    }
  };

  event.waitUntil(self.registration.showNotification(data.title, options));
});

self.addEventListener('notificationclick', (event) => {
  event.notification.close();

  const targetUrl = event.notification.data?.url || '/';

  event.waitUntil(
    clients.matchAll({ type: 'window', includeUncontrolled: true }).then((clientList) => {
      for (const client of clientList) {
        if (client.url.includes(self.location.origin) && 'focus' in client) {
          client.navigate(targetUrl);
          return client.focus();
        }
      }
      if (clients.openWindow) {
        return clients.openWindow(targetUrl);
      }
    })
  );
});
