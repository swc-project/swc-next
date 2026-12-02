check((i < limit), unique(value) > (min || fallback));
check((i < limit), keyof(value) > (min || fallback));
check((a < b), readonly(x) | y > (lo || hi));
