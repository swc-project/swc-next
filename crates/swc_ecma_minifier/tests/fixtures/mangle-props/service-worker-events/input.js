self.addEventListener("fetch", (event) => { event.respondWith(event.preloadResponse || fetch(event.request)); });
self.addEventListener("install", (event) => { event.waitUntil(caches.open("v1")); });
self.addEventListener("notificationclick", (event) => { event.notification.close(); event.waitUntil(clients.openWindow("/")); });
export const ids = (event) => [event.clientId, event.resultingClientId, event.lastChance];
export const local = { userKey: 1 };
