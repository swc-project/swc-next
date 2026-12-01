chart.series().project(point => ({ latitude: point.location.latitude, longitude: point.location.longitude }), bounds);
