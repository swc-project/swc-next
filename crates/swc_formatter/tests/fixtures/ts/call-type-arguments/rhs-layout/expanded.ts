function f() {
  const cb =
    vi.fn<
      (
        data: {
          id: number;
          text: string;
        },
        variables: { text: string },
      ) => void
    >();
}
