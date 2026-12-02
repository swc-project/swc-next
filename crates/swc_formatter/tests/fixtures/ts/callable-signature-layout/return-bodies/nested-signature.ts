type Handler = (id: Id) => (key: Key) => { ok: true } & { value: ResponseBody };
