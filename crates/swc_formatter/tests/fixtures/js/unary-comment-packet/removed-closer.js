const disabled = !((
  isOffline() || // network
  mode == null
) // check
);
