chart.series().project(point => ({ latitude: point.location.latitude, longitude: point.location.longitude }), [[minX, maxX], [minY, maxY]]);
