const definitions = {
  // @ts-expect-error
  VALUE: runtimeValue(() => {
    return readFile();
  }, [file]),
};

// @ts-ignore
useEffect(() => { run(); }, [value]);

/* @ts-ignore */
useImperativeHandle(ref, () => {
  return { focus, select };
}, [focus, select]);

// @ts-expect-error
test("names the group by the label and keeps the thumb names and description", () => {
  renderSlider();
});
