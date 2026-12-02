const fetchUser = vi.fn<
  Promise<{
    id: string;
    name: string;
  }>
>();
