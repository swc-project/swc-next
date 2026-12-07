app.telemetry.track = () => {};
app.telemetry.count++;
[app.telemetry.last] = [1];
delete app.telemetry.track;
delete app.telemetry?.track;
DEBUG.level = 1;
app.telemetry.track();
