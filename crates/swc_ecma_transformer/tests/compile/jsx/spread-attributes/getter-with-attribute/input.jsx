<Comp
  {...{
    get value() {
      sideEffect();
      return 1;
    },
  }}
  other={2}
/>;
