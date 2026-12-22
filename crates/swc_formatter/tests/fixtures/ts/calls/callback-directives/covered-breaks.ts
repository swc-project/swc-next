// @ts-ignore
useEffect(
  () => {
    run();
  },
  [value],
);

// @ts-expect-error
useImperativeHandle(ref,
  () => {
    return { focus };
  },
  [focus],
);

// @ts-ignore
useEffect(() => { run(); }, [value],
);
