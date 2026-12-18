<Comp
  {...{
    get value() {
      sideEffect();
      return 1;
    },
  }}
/>;
