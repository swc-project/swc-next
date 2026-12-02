const response = read<{ [K in keyof T]: T[K] }>();
