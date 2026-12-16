export const reload = (event) => event.request.isReloadNavigation || event.request.isHistoryNavigation;
export const stream = (event) => event.request.textStream();
export const local = { userKey: 1 };
