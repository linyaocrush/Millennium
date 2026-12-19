-- Parity tests for the Lua CJSON implementation (original api/json.c semantics).
-- Golden values were captured from the C implementation before porting.
local json = require('json')

local function fail(msg)
  error(msg, 2)
end

local function eq(actual, expected, label)
  if actual ~= expected then
    fail(string.format('%s: expected %s, got %s', tostring(label), tostring(expected), tostring(actual)))
  end
end

local function core_error(err)
  local s = tostring(err)
  return (s:gsub('^.-:%d+: ', '', 1))
end

-- pcall helper expecting an error; checks the core message (without file:line).
local function expect_error(label, expected_msg, fn, ...)
  local ok, err = pcall(fn, ...)
  if ok then
    fail(label .. ': expected error "' .. expected_msg .. '", got success')
  end
  eq(core_error(err), expected_msg, label)
end

local function expect_ok(label, fn, ...)
  local ok, err = pcall(fn, ...)
  if not ok then
    fail(label .. ': unexpected error: ' .. tostring(err))
  end
  return err
end

-- ===== configuration defaults / setters =====
local c = json.new()
do
  local convert, ratio, safe = c.encode_sparse_array()
  eq(convert, false, 'default sparse convert')
  eq(ratio, 2, 'default sparse ratio')
  eq(safe, 10, 'default sparse safe')
  eq(c.encode_max_depth(), 1000, 'default encode max depth')
  eq(c.decode_max_depth(), 1000, 'default decode max depth')
  eq(c.encode_number_precision(), 14, 'default number precision')
  eq(c.encode_keep_buffer(), true, 'default keep buffer')
  eq(c.encode_invalid_numbers(), false, 'default encode invalid numbers')
  eq(c.decode_invalid_numbers(), true, 'default decode invalid numbers')
  eq(c.encode_empty_table_as_object(), true, 'default empty table as object')
  eq(c.decode_array_with_array_mt(), false, 'default decode array mt')
  eq(c.encode_escape_forward_slash(), true, 'default escape slash')
  eq(c.encode_skip_unsupported_value_types(), false, 'default skip unsupported')

  local a, b, d = c.encode_sparse_array(true, 3, 4)
  eq(a, true, 'sparse set convert')
  eq(b, 3, 'sparse set ratio')
  eq(d, 4, 'sparse set safe')
  a, b, d = c.encode_sparse_array()
  eq(a, true, 'sparse get convert')
  eq(b, 3, 'sparse get ratio')
  eq(d, 4, 'sparse get safe')
  a, b, d = c.encode_sparse_array('off', 0, 0)
  eq(a, false, 'sparse string off')
  eq(b, 0, 'sparse ratio 0')
  eq(d, 0, 'sparse safe 0')
  a, b, d = c.encode_sparse_array('on')
  eq(a, true, 'sparse string on')
  a, b, d = c.encode_sparse_array(false)
  eq(a, false, 'sparse bool false')
  eq(c.encode_empty_table_as_object(false), false, 'empty table as object false')
  eq(c.encode_empty_table_as_object(), false, 'empty table getter')
  eq(c.encode_empty_table_as_object(true), true, 'empty table true')
  eq(c.decode_array_with_array_mt(true), true, 'decode array mt true')
  eq(c.decode_array_with_array_mt(), true, 'decode array mt getter')
  eq(c.encode_skip_unsupported_value_types(true), true, 'skip unsupported true')
  eq(c.encode_skip_unsupported_value_types(), true, 'skip unsupported getter')

  eq(c.encode_max_depth(5), 5, 'encode max depth set')
  eq(c.encode_max_depth(), 5, 'encode max depth get')
  eq(c.decode_max_depth(6), 6, 'decode max depth set')
  eq(c.decode_max_depth(), 6, 'decode max depth get')
  eq(c.encode_number_precision(16), 16, 'precision max')
  eq(c.encode_number_precision(1), 1, 'precision min')
  eq(c.encode_number_precision(14), 14, 'precision restore')
  eq(c.encode_keep_buffer(false), false, 'keep buffer false')
  eq(c.encode_keep_buffer(), false, 'keep buffer getter false')
  eq(c.encode_keep_buffer(true), true, 'keep buffer true')
  eq(c.encode_keep_buffer(), true, 'keep buffer getter true')

  eq(c.encode_invalid_numbers('on'), true, 'encode invalid on')
  eq(c.encode_invalid_numbers(), true, 'encode invalid getter on')
  eq(c.encode_invalid_numbers('null'), 'null', 'encode invalid null')
  eq(c.encode_invalid_numbers(), 'null', 'encode invalid getter null')
  eq(c.encode_invalid_numbers(true), true, 'encode invalid bool true')
  eq(c.encode_invalid_numbers(false), false, 'encode invalid bool false')
  eq(c.encode_invalid_numbers('off'), false, 'encode invalid off')
  eq(c.decode_invalid_numbers(false), false, 'decode invalid false')
  eq(c.decode_invalid_numbers(), false, 'decode invalid getter false')
  eq(c.decode_invalid_numbers(true), true, 'decode invalid true')

  -- nil arguments leave settings untouched and return current values
  a, b, d = c.encode_sparse_array(nil, nil, nil)
  eq(a, false, 'sparse nil args convert')
  eq(b, 0, 'sparse nil args ratio')
  eq(d, 0, 'sparse nil args safe')
  eq(c.encode_max_depth(nil), 5, 'max depth nil arg')
  eq(c.decode_max_depth(nil), 6, 'decode max depth nil arg')
  eq(c.encode_number_precision(nil), 14, 'precision nil arg')
  eq(c.encode_invalid_numbers(nil), false, 'encode invalid nil arg')
  eq(c.encode_keep_buffer(nil), true, 'keep buffer nil arg')

  -- integer option conversion matches C int truncation + luaL_checkinteger
  eq(c.encode_max_depth(3.7), 3, 'max depth float truncation')
  eq(c.encode_max_depth('4'), 4, 'max depth numeric string')
  eq(c.encode_max_depth('0x10'), 16, 'max depth hex numeric string')

  expect_error('sparse bad enum', "bad argument #1 to '?' (invalid option '1')", c.encode_sparse_array, 1)
  expect_error('sparse bad enum string', "bad argument #1 to '?' (invalid option 'yes')", c.encode_sparse_array, 'yes')
  expect_error('sparse ratio negative', "bad argument #1 to '?' (expected integer between 0 and 2147483647)", c.encode_sparse_array, false, -1, 0)
  expect_error('sparse ratio overflow', "bad argument #1 to '?' (expected integer between 0 and 2147483647)", c.encode_sparse_array, false, 2147483648, 0)
  expect_error('sparse too many args', "bad argument #4 to '?' (found too many arguments)", c.encode_sparse_array, false, 2, 10, 1)
  expect_error('max depth zero', "bad argument #1 to '?' (expected integer between 1 and 2147483647)", c.encode_max_depth, 0)
  expect_error('max depth overflow', "bad argument #1 to '?' (expected integer between 1 and 2147483647)", c.encode_max_depth, 2147483648)
  expect_error('max depth bad string', "bad argument #1 to '?' (number expected, got string)", c.encode_max_depth, 'x')
  expect_error('max depth boolean', "bad argument #1 to '?' (number expected, got boolean)", c.encode_max_depth, true)
  expect_error('max depth inf', "bad argument #1 to '?' (expected integer between 1 and 2147483647)", c.encode_max_depth, 1 / 0)
  expect_error('max depth nan', "bad argument #1 to '?' (expected integer between 1 and 2147483647)", c.encode_max_depth, 0 / 0)
  expect_error('precision 17', "bad argument #1 to '?' (expected integer between 1 and 16)", c.encode_number_precision, 17)
  expect_error('precision 0', "bad argument #1 to '?' (expected integer between 1 and 16)", c.encode_number_precision, 0)
  expect_error('invalid numbers bad option', "bad argument #1 to '?' (invalid option 'maybe')", c.encode_invalid_numbers, 'maybe')
end

-- ===== module fields and new isolation =====
do
  eq(json._NAME, 'cjson', 'module name')
  eq(json._VERSION, '2.1.0.11', 'module version')
  eq(type(json.null), 'userdata', 'null type')
  eq(json.null == json.null, true, 'null sentinel equality')
  eq(json.null == json.empty_array, false, 'null differs from empty_array')
  eq(type(json.empty_array), 'userdata', 'empty_array type')
  eq(type(json.array_mt), 'table', 'array_mt type')
  eq(type(json.empty_array_mt), 'table', 'empty_array_mt type')
  eq(json.array_mt ~= json.empty_array_mt, true, 'array metatables distinct')

  local m1, m2 = json.new(), json.new()
  eq(m1.array_mt, json.array_mt, 'array_mt reused via registry')
  eq(m2.empty_array_mt, json.empty_array_mt, 'empty_array_mt reused via registry')
  eq(m1.empty_array, m1.empty_array, 'empty_array stable')
  m1.encode_max_depth(3)
  eq(m1.encode_max_depth(), 3, 'new instance set')
  eq(m2.encode_max_depth(), 1000, 'new instance isolated')
end

-- ===== encode primitives / strings / numbers =====
local d = json.new()
do
  expect_error('encode no args', "bad argument #1 to '?' (expected 1 argument)", d.encode)
  expect_error('encode two args', "bad argument #1 to '?' (expected 1 argument)", d.encode, 1, 2)
  expect_error('decode no args', "bad argument #1 to '?' (expected 1 argument)", d.decode)
  expect_error('decode two args', "bad argument #1 to '?' (expected 1 argument)", d.decode, '1', 2)

  eq(d.encode(nil), 'null', 'encode nil')
  eq(d.encode(true), 'true', 'encode true')
  eq(d.encode(false), 'false', 'encode false')
  eq(d.encode(42), '42', 'encode int')
  eq(d.encode(-0.0), '-0', 'encode negative zero')
  eq(d.encode(0.1), '0.1', 'encode 0.1')
  eq(d.encode(math.pi), '3.1415926535898', 'encode pi default precision')
  eq(d.encode(1e20), '1e+20', 'encode 1e20')
  eq(d.encode(1e-7), '1e-07', 'encode 1e-7')
  eq(d.encode(9007199254740992), '9.007199254741e+15', 'encode 2^53')
  eq(d.encode(1.7976931348623157e308), '1.7976931348623e+308', 'encode max double')
  eq(d.encode(json.null), 'null', 'encode null sentinel')
  eq(d.encode(json.empty_array), '[]', 'encode empty_array sentinel')

  local ctrl = string.char(0, 1, 7, 8, 9, 10, 11, 12, 13, 14, 31, 34, 47, 92, 127, 128, 255)
  local expected_ctrl = '"'
    .. [[\u0000\u0001\u0007\b\t\n\u000b\f\r\u000e\u001f\"\/\\\u007f]]
    .. string.char(128, 255)
    .. '"'
  eq(d.encode(ctrl), expected_ctrl, 'encode escape table')
  eq(d.encode(string.char(0) .. 'a' .. string.char(0)), [["\u0000a\u0000"]], 'encode embedded NUL')
  local utf8 = 'héllo 世界 😀'
  eq(d.encode(utf8), '"' .. utf8 .. '"', 'encode UTF-8 passes through')
  eq(d.encode(''), '""', 'encode empty string')
  eq(d.encode([["quoted"]]), [["\"quoted\""]], 'encode quotes')

  -- forward slash toggle is process-wide in the C implementation
  local e1, e2 = json.new(), json.new()
  eq(e1.encode_escape_forward_slash(false), false, 'slash set false')
  eq(e1.encode('a/b'), '"a/b"', 'slash false e1')
  eq(e2.encode('a/b'), '"a/b"', 'slash false affects e2')
  eq(e2.encode_escape_forward_slash(true), true, 'slash set true')
  eq(e1.encode('a/b'), '"a\\/b"', 'slash true affects e1')
  eq(e2.encode('a/b'), '"a\\/b"', 'slash true e2')
  eq(e2.encode_escape_forward_slash(), true, 'slash getter')
end

-- ===== number precision formatting =====
do
  local p = json.new()
  local nums = { 0, -1, 0.1, 1.5, 123456789012345, 1.234567890123456, 1e20, 1e-7, math.pi, 1 / 3 }
  local expected = {
    '0,-1,0.1,2,1e+14,1,1e+20,1e-07,3,0.3',
    '0,-1,0.1,1.5,1.2e+14,1.2,1e+20,1e-07,3.1,0.33',
    '0,-1,0.1,1.5,1.23e+14,1.23,1e+20,1e-07,3.14,0.333',
    '0,-1,0.1,1.5,1.235e+14,1.235,1e+20,1e-07,3.142,0.3333',
    '0,-1,0.1,1.5,1.2346e+14,1.2346,1e+20,1e-07,3.1416,0.33333',
    '0,-1,0.1,1.5,1.23457e+14,1.23457,1e+20,1e-07,3.14159,0.333333',
    '0,-1,0.1,1.5,1.234568e+14,1.234568,1e+20,1e-07,3.141593,0.3333333',
    '0,-1,0.1,1.5,1.2345679e+14,1.2345679,1e+20,1e-07,3.1415927,0.33333333',
    '0,-1,0.1,1.5,1.23456789e+14,1.23456789,1e+20,1e-07,3.14159265,0.333333333',
    '0,-1,0.1,1.5,1.23456789e+14,1.23456789,1e+20,1e-07,3.141592654,0.3333333333',
    '0,-1,0.1,1.5,1.2345678901e+14,1.2345678901,1e+20,1e-07,3.1415926536,0.33333333333',
    '0,-1,0.1,1.5,1.23456789012e+14,1.23456789012,1e+20,1e-07,3.14159265359,0.333333333333',
    '0,-1,0.1,1.5,1.234567890123e+14,1.234567890123,1e+20,1e-07,3.14159265359,0.3333333333333',
    '0,-1,0.1,1.5,1.2345678901234e+14,1.2345678901235,1e+20,1e-07,3.1415926535898,0.33333333333333',
    '0,-1,0.1,1.5,123456789012345,1.23456789012346,1e+20,1e-07,3.14159265358979,0.333333333333333',
    '0,-1,0.1,1.5,123456789012345,1.234567890123456,1e+20,1e-07,3.141592653589793,0.3333333333333333',
  }
  for prec = 1, 16 do
    eq(p.encode_number_precision(prec), prec, 'precision set ' .. prec)
    local parts = {}
    for i = 1, #nums do
      parts[i] = p.encode(nums[i])
    end
    eq(table.concat(parts, ','), expected[prec], 'precision output ' .. prec)
  end
end

-- ===== invalid numbers =====
do
  local inv = json.new()
  expect_error('encode NaN off', 'Cannot serialise number: must not be NaN or Infinity', inv.encode, 0 / 0)
  expect_error('encode Inf off', 'Cannot serialise number: must not be NaN or Infinity', inv.encode, 1 / 0)
  expect_error('encode -Inf off', 'Cannot serialise number: must not be NaN or Infinity', inv.encode, -1 / 0)

  eq(inv.encode_invalid_numbers('on'), true, 'set invalid on')
  eq(inv.encode(0 / 0), 'NaN', 'encode NaN on')
  eq(inv.encode(1 / 0), 'Infinity', 'encode Inf on')
  eq(inv.encode(-1 / 0), '-Infinity', 'encode -Inf on')
  eq(inv.encode({ 0 / 0, 1 / 0, -1 / 0 }), '[NaN,Infinity,-Infinity]', 'encode invalid array on')

  eq(inv.encode_invalid_numbers('null'), 'null', 'set invalid null')
  eq(inv.encode(0 / 0), 'null', 'encode NaN null')
  eq(inv.encode(1 / 0), 'null', 'encode Inf null')
  eq(inv.encode(-1 / 0), 'null', 'encode -Inf null')
  eq(inv.encode({ 0 / 0, 1 / 0, -1 / 0 }), '[null,null,null]', 'encode invalid array null')
  eq(inv.encode_invalid_numbers('off'), false, 'set invalid off')
  eq(inv.encode_invalid_numbers(), false, 'invalid getter off')
end

-- ===== decode numbers and invalid number modes =====
local dc = json.new()
do
  eq(dc.decode('true'), true, 'decode true')
  eq(dc.decode('false'), false, 'decode false')
  eq(dc.decode('null') == json.null, true, 'decode null sentinel')
  eq(dc.decode('null') == nil, false, 'decoded null is not nil')
  eq(dc.decode('42'), 42, 'decode integer')
  eq(dc.decode('-17'), -17, 'decode negative integer')
  eq(dc.decode('1.25'), 1.25, 'decode float')
  eq(dc.decode('1e3'), 1000, 'decode exponent')
  eq(string.format('%.17g', dc.decode('9223372036854775808')), '9.2233720368547758e+18', 'decode huge int')
  eq(string.format('%.17g', dc.decode('-9223372036854775809')), '-9.2233720368547758e+18', 'decode huge negative int')
  eq(dc.decode('1.'), 1, 'decode trailing dot tolerated')
  eq(dc.decode('0'), 0, 'decode zero')
  eq(dc.decode('-0'), 0, 'decode negative zero')
  eq(dc.decode('0.0'), 0, 'decode zero float')

  dc.decode_invalid_numbers(false)
  local strict = {
    { 'NaN', 'Expected value but found invalid token at character 1' },
    { 'Infinity', 'Expected value but found invalid token at character 1' },
    { '-Infinity', 'Expected value but found invalid number at character 1' },
    { '+1', 'Expected value but found invalid token at character 1' },
    { '0x10', 'Expected value but found invalid number at character 1' },
    { '0X10', 'Expected value but found invalid number at character 1' },
    { '-0x10', 'Expected value but found invalid number at character 1' },
    { '01', 'Expected value but found invalid number at character 1' },
    { '-01', 'Expected value but found invalid number at character 1' },
    { '.5', 'Expected value but found invalid token at character 1' },
    { '1e', 'Expected the end but found invalid token at character 2' },
    { 'nan', 'Expected value but found invalid token at character 1' },
    { 'inf', 'Expected value but found invalid token at character 1' },
    { 'abc', 'Expected value but found invalid token at character 1' },
  }
  for i = 1, #strict do
    expect_error('decode strict ' .. strict[i][1], strict[i][2], dc.decode, strict[i][1])
  end

  dc.decode_invalid_numbers(true)
  local nan = dc.decode('NaN')
  eq(nan ~= nan, true, 'decode loose NaN')
  eq(dc.decode('Infinity'), math.huge, 'decode loose Infinity')
  eq(dc.decode('-Infinity'), -math.huge, 'decode loose -Infinity')
  eq(dc.decode('+1'), 1, 'decode loose +1')
  eq(dc.decode('0x10'), 16, 'decode loose hex')
  eq(dc.decode('-0x10'), -16, 'decode loose negative hex')
  eq(dc.decode('01'), 1, 'decode loose leading zero')
  eq(dc.decode('-01'), -1, 'decode loose negative leading zero')
  local nan2 = dc.decode('nan')
  eq(nan2 ~= nan2, true, 'decode loose lowercase nan')
  eq(dc.decode('inf'), math.huge, 'decode loose lowercase inf')
  expect_error('decode loose 0X10', 'Expected the end but found invalid token at character 2', dc.decode, '0X10')
  expect_error('decode loose .5', 'Expected value but found invalid token at character 1', dc.decode, '.5')
  expect_error('decode loose 1e', 'Expected the end but found invalid token at character 2', dc.decode, '1e')
  expect_error('decode loose abc', 'Expected value but found invalid token at character 1', dc.decode, 'abc')
  dc.decode_invalid_numbers(true)
end

-- ===== encode/decode strings and unicode =====
do
  local s = d.decode([["h\u00e9 \u4e16 \ud83d\ude00"]])
  eq(s, 'hé 世 😀', 'decode unicode escapes incl surrogate pair')
  local esc = d.decode([["\"\\\/\b\t\n\f\r"]])
  eq(esc, string.char(34, 92, 47, 8, 9, 10, 12, 13), 'decode string escapes')
  local nul = d.decode([["a\u0000b"]])
  eq(#nul, 3, 'decoded embedded NUL length')
  eq(nul, 'a' .. string.char(0) .. 'b', 'decoded embedded NUL content')
  eq(d.decode([["\u0000"]]), string.char(0), 'decoded single NUL string')
  local raw = d.decode([["hé 世 😀"]])
  eq(raw, 'hé 世 😀', 'decode raw UTF-8')
  eq(d.decode([["\uD83D\uDE00x"]]), '😀x', 'decode surrogate pair followed by x')
  eq(d.decode([["\u007f"]]), string.char(127), 'decode u007f')
  eq(d.decode([["\uffff"]]), string.char(0xef, 0xbf, 0xbf), 'decode uffff')

  -- encode/decode round-trips
  eq(d.encode(d.decode('[1,2,3]')), '[1,2,3]', 'roundtrip array')
  local obj = d.decode('{"a":1,"b":[true,null]}')
  eq(obj.a, 1, 'decoded object field a')
  eq(obj.b[1], true, 'decoded object array bool')
  eq(obj.b[2] == json.null, true, 'decoded object array null')
  eq(d.encode(d.decode('"\\u0000"')), [["\u0000"]], 'roundtrip NUL string')
  eq(d.encode(d.decode('[]')), '{}', 'decoded empty array encodes as empty table object')
end

-- ===== tables, sentinels, metatables =====
do
  eq(d.encode({ 1, 2, 3 }), '[1,2,3]', 'encode array')
  eq(d.encode({ 1, nil, 3 }), '[1,null,3]', 'encode array nil hole')
  eq(d.encode({}), '{}', 'encode empty table as object')
  local mtc = json.new()
  mtc.encode_empty_table_as_object(false)
  eq(mtc.encode({}), '[]', 'encode empty table as array config')
  eq(mtc.encode({ a = 1 }), '{"a":1}', 'nonempty object still object')
  eq(mtc.encode({ 1 }), '[1]', 'nonempty array still array')
  eq(mtc.encode(setmetatable({}, json.empty_array_mt)), '[]', 'empty_array_mt table encodes []')
  eq(mtc.encode(setmetatable({ x = 1 }, json.empty_array_mt)), '[]', 'empty_array_mt ignores entries')
  local am = setmetatable({}, json.array_mt)
  eq(d.encode(am), '[]', 'array_mt empty encodes []')
  local am2 = setmetatable({ [1] = 1 }, json.array_mt)
  eq(d.encode(am2), '[1]', 'array_mt array encodes raw')
  eq(d.encode(setmetatable({ x = 1 }, json.array_mt)), '[]', 'array_mt ignores non-array entries')

  eq(d.encode({ a = 1 }), '{"a":1}', 'encode object')
  eq(d.encode({ [1.5] = 1 }), '{"1.5":1}', 'number key float')
  expect_error('boolean key', 'Cannot serialise boolean: table key must be a number or string', d.encode, { [true] = 1 })
  expect_error('function key', 'Cannot serialise function: table key must be a number or string', d.encode, { [print] = 1 })
  expect_error('function value', 'Cannot serialise function: type not supported', d.encode, print)
  expect_error('userdata value', 'Cannot serialise userdata: type not supported', d.encode, io.stdout)
  expect_error('number key inf', 'Cannot serialise number: must not be NaN or Infinity', d.encode, { [1 / 0] = 'v' })

  -- other lightuserdata values emit no bytes (preserved lua-cjson quirk)
  local function mk()
    local up
    return function() return up end
  end
  local lud = debug.upvalueid(mk(), 1)
  eq(d.encode(lud), '', 'unknown lightuserdata encodes empty')
  eq(d.encode({ 1, lud, 3 }), '[1,,3]', 'unknown lightuserdata inside array')
  eq(d.encode({ a = lud }), '{"a":}', 'unknown lightuserdata as object value')

  -- __len metamethod
  local len1 = setmetatable({ [1] = 'a', [2] = 'b' }, { __len = function() return 2 end })
  eq(d.encode(len1), '["a","b"]', '__len non-array_mt reads table values via gettable')
  local lenmt = setmetatable({}, { __len = function() return 2 end, [1] = 'a', [2] = 'b' })
  eq(d.encode(lenmt), '[null,null]', '__len non-array_mt ignores metatable entries without __index')
  local len2 = setmetatable({}, { __len = function() return '3' end })
  eq(d.encode(len2), '[null,null,null]', '__len numeric string converted')
  eq(d.encode(setmetatable({}, { __len = function() return 0 end })), '[]', '__len zero')
  eq(d.encode(setmetatable({}, { __len = function() return -1 end })), '[]', '__len negative')
  eq(d.encode(setmetatable({}, { __len = function() return 1 / 0 end })), '[]', '__len inf')
  eq(d.encode(setmetatable({}, { __len = function() return 0 / 0 end })), '[]', '__len nan')
  eq(d.encode(setmetatable({}, { __len = function() return 1e20 end })), '[]', '__len huge')
  expect_error('__len error', 'boom', d.encode, setmetatable({}, { __len = function() error('boom') end }))
  eq(d.encode({ 1, 2 }), '[1,2]', 'stack intact after __len error')

  -- skip unsupported values
  local sk = json.new()
  eq(sk.encode_skip_unsupported_value_types(true), true, 'enable skip unsupported')
  eq(sk.encode(print), '', 'skip top-level unsupported')
  eq(sk.encode({ 1, print, 3 }), '[1,3]', 'skip middle array element')
  eq(sk.encode({ print, 3 }), '[3]', 'skip first array element')
  eq(sk.encode({ 1, print }), '[1]', 'skip last array element')
  eq(sk.encode({ a = print }), '{}', 'skip only object value')
  eq(sk.encode({ 1, json.null, 3 }), '[1,null,3]', 'null not skipped')
  expect_error('skip does not allow bad key', 'Cannot serialise function: table key must be a number or string', sk.encode, { [print] = 1 })
end

-- ===== sparse arrays =====
do
  local t1 = { [1] = 1, [5] = 2 }
  local t2 = { [1] = 1, [2] = 2, [10] = 3, [11] = 4 }

  local s = json.new()
  -- default convert=false ratio=2 safe=10
  eq(s.encode(t1), '[1,null,null,null,2]', 'sparse default t1')
  expect_error('sparse default t2', 'Cannot serialise table: excessively sparse array', s.encode, t2)

  -- ratio 0 always allows sparse
  s.encode_sparse_array(false, 0, 0)
  eq(s.encode(t1), '[1,null,null,null,2]', 'sparse ratio0 t1')
  eq(s.encode(t2), '[1,2,null,null,null,null,null,null,null,3,4]', 'sparse ratio0 t2')

  -- ratio 1 with safe
  s.encode_sparse_array(false, 1, 0)
  expect_error('sparse ratio1 safe0', 'Cannot serialise table: excessively sparse array', s.encode, t1)
  s.encode_sparse_array(false, 1, 10)
  eq(s.encode(t1), '[1,null,null,null,2]', 'sparse ratio1 safe10 t1')
  expect_error('sparse ratio1 safe10 t2', 'Cannot serialise table: excessively sparse array', s.encode, t2)
  s.encode_sparse_array(false, 1, 100)
  eq(s.encode(t1), '[1,null,null,null,2]', 'sparse ratio1 safe100 t1')
  eq(s.encode(t2), '[1,2,null,null,null,null,null,null,null,3,4]', 'sparse ratio1 safe100 t2')

  -- ratio 3 allows both
  s.encode_sparse_array(false, 3, 0)
  eq(s.encode(t1), '[1,null,null,null,2]', 'sparse ratio3 t1')
  eq(s.encode(t2), '[1,2,null,null,null,null,null,null,null,3,4]', 'sparse ratio3 t2')

  -- convert=true encodes sparse arrays as objects
  s.encode_sparse_array(true, 1, 0)
  local enc1 = s.encode(t1)
  eq(enc1:sub(1, 1), '{', 'sparse convert t1 object')
  local dec1 = s.decode(enc1)
  eq(dec1['1'], 1, 'sparse convert t1 key 1')
  eq(dec1['5'], 2, 'sparse convert t1 key 5')
  local enc2 = s.encode(t2)
  eq(enc2:sub(1, 1), '{', 'sparse convert t2 object')
  local dec2 = s.decode(enc2)
  eq(dec2['1'], 1, 'sparse convert t2 key 1')
  eq(dec2['11'], 4, 'sparse convert t2 key 11')

  -- non-integer / zero / negative keys make it an object
  local mixed = s.decode(s.encode({ [1] = 'a', x = 1 }))
  eq(mixed['1'], 'a', 'mixed table number key')
  eq(mixed.x, 1, 'mixed table string key')
  local z = s.decode(s.encode({ [0] = 'z', [1] = 'a' }))
  eq(z['0'], 'z', 'zero key object')
  local n = s.decode(s.encode({ [-1] = 'n', [1] = 'a' }))
  eq(n['-1'], 'n', 'negative key object')
  local fr = s.decode(s.encode({ [1.5] = 'f', [1] = 'a' }))
  eq(fr['1.5'], 'f', 'fractional key object')

  -- huge numeric keys fold to INT_MIN in C double->int conversion -> object
  local big = s.decode(s.encode({ [2147483648] = 'v' }))
  eq(big['2147483648'], 'v', 'key 2^31 becomes object key')
  local infkey = { [1 / 0] = 'v' }
  expect_error('infinite key error', 'Cannot serialise number: must not be NaN or Infinity', s.encode, infkey)
  s.encode_sparse_array(false, 2, 10)
  expect_error('key INT_MAX sparse', 'Cannot serialise table: excessively sparse array', s.encode, { [2147483647] = 'v' })

  -- sparse error with metatable still reports table type before __index use
  local sp = json.new()
  sp.encode_sparse_array(false, 2, 0)
  expect_error('sparse with metatable', 'Cannot serialise table: excessively sparse array', sp.encode,
    setmetatable({ [1] = 1, [5] = 2 }, { __index = function() return 9 end }))
end

-- ===== depth limits and cycles =====
do
  local dep = json.new()
  dep.encode_max_depth(2)
  eq(dep.encode({ a = { b = 1 } }), '{"a":{"b":1}}', 'encode depth 2 ok')
  expect_error('encode depth 2 fail', 'Cannot serialise, excessive nesting (3)', dep.encode, { a = { b = { c = 1 } } })
  expect_error('encode depth 2 fail array', 'Cannot serialise, excessive nesting (3)', dep.encode, { 1, { 2, { 3 } } })
  dep.encode_max_depth(1)
  eq(dep.encode({ 1 }), '[1]', 'encode depth 1 ok')
  expect_error('encode depth 1 fail', 'Cannot serialise, excessive nesting (2)', dep.encode, { { 1 } })

  local dd = json.new()
  dd.decode_max_depth(2)
  eq(dd.decode('{"a":{"b":1}}').a.b, 1, 'decode depth 2 ok')
  expect_error('decode depth 2 fail', 'Found too many nested data structures (3) at character 11', dd.decode, '{"a":{"b":{"c":1}}}')
  expect_error('decode depth 2 fail arr', 'Found too many nested data structures (3) at character 3', dd.decode, '[[[1]]]')
  local dd1 = json.new()
  dd1.decode_max_depth(1)
  expect_error('decode depth 1 position', 'Found too many nested data structures (2) at character 8', dd1.decode, '  {"a":[1]}')

  local cyc = {}
  cyc[1] = cyc
  expect_error('cyclic array', 'Cannot serialise, excessive nesting (1001)', d.encode, cyc)
  local cyc2 = {}
  cyc2.a = cyc2
  expect_error('cyclic object', 'Cannot serialise, excessive nesting (1001)', d.encode, cyc2)

  -- valid default-depth-1000 nesting must work in unoptimized debug builds
  local n = 1000
  local deep_root = {}
  local dcur = deep_root
  for i = 2, n do
    local nxt = {}
    dcur[1] = nxt
    dcur = nxt
  end
  local deep_enc = d.encode(deep_root)
  eq(deep_enc, string.rep('[', n - 1) .. '{}' .. string.rep(']', n - 1), 'encode valid array depth 1000')
  local deep_dec = d.decode(deep_enc)
  local counted = 1
  while type(deep_dec) == 'table' do
    deep_dec = deep_dec[1]
    if deep_dec ~= nil then
      counted = counted + 1
    end
  end
  eq(counted, n, 'decode valid array depth 1000')

  local deep_obj_root = {}
  local ocur = deep_obj_root
  for i = 2, n do
    local nxt = {}
    ocur.a = nxt
    ocur = nxt
  end
  local deep_obj_enc = d.encode(deep_obj_root)
  eq(deep_obj_enc, string.rep('{"a":', n - 1) .. '{}' .. string.rep('}', n - 1), 'encode valid object depth 1000')
  local deep_obj_dec = d.decode(deep_obj_enc)
  local ocounted = 1
  while type(deep_obj_dec) == 'table' do
    deep_obj_dec = deep_obj_dec.a
    if deep_obj_dec ~= nil then
      ocounted = ocounted + 1
    end
  end
  eq(ocounted, n, 'decode valid object depth 1000')

  local too_deep = string.rep('[', 1001) .. '1' .. string.rep(']', 1001)
  expect_error('decode depth 1001 limit', 'Found too many nested data structures (1001) at character 1001', d.decode, too_deep)
end

-- ===== decode errors, positions and encodings =====
do
  local cases = {
    { '', 'Expected value but found T_END at character 1' },
    { ' ', 'Expected value but found T_END at character 2' },
    { '{', 'Expected object key string but found T_END at character 2' },
    { '}', 'Expected value but found T_OBJ_END at character 1' },
    { '[', 'Expected value but found T_END at character 2' },
    { ']', 'Expected value but found T_ARR_END at character 1' },
    { '{]', 'Expected object key string but found T_ARR_END at character 2' },
    { '[}', 'Expected value but found T_OBJ_END at character 2' },
    { '{"a"}', 'Expected colon but found T_OBJ_END at character 5' },
    { '{"a":}', 'Expected value but found T_OBJ_END at character 6' },
    { '{"a":1,}', 'Expected object key string but found T_OBJ_END at character 8' },
    { '[1,]', 'Expected value but found T_ARR_END at character 4' },
    { '[1 2]', 'Expected comma or array end but found T_INTEGER at character 4' },
    { 'tru', 'Expected value but found invalid token at character 1' },
    { 'truex', 'Expected the end but found invalid token at character 5' },
    { 'falsex', 'Expected the end but found invalid token at character 6' },
    { 'nullx', 'Expected the end but found invalid token at character 5' },
    { 'nul', 'Expected value but found invalid token at character 1' },
    { 'x', 'Expected value but found invalid token at character 1' },
    { '@', 'Expected value but found invalid token at character 1' },
    { '"abc', 'Expected value but found unexpected end of string at character 5' },
    { '"a\\x"', 'Expected value but found invalid escape code at character 3' },
    { '"\\u12"', 'Expected value but found invalid unicode escape code at character 2' },
    { '"\\uZZZZ"', 'Expected value but found invalid unicode escape code at character 2' },
    { '"\\ud800"', 'Expected value but found invalid unicode escape code at character 2' },
    { '"\\udc00"', 'Expected value but found invalid unicode escape code at character 2' },
    { '"\\ud800\\u0041"', 'Expected value but found invalid unicode escape code at character 2' },
    { '1.2.3', 'Expected the end but found invalid token at character 4' },
    { '1e+', 'Expected the end but found invalid token at character 2' },
    { '{"a":1} extra', 'Expected the end but found invalid token at character 9' },
    { '[] []', 'Expected the end but found T_ARR_BEGIN at character 4' },
    { '{"a" 1}', 'Expected colon but found T_INTEGER at character 6' },
    { '[1,2', 'Expected comma or array end but found T_END at character 5' },
    { '{"\\u12":1}', 'Expected object key string but found invalid unicode escape code at character 3' },
    { '1 2', 'Expected the end but found T_INTEGER at character 3' },
    { '"a\0b"', 'Expected value but found unexpected end of string at character 3' },
  }
  for i = 1, #cases do
    expect_error('decode error ' .. i, cases[i][2], d.decode, cases[i][1])
  end

  local dup = d.decode('{"a":1,"a":2}')
  eq(dup.a, 2, 'decode duplicate key last wins')

  -- UTF-16 / UTF-32 detection (NUL in first two bytes)
  expect_error('decode UTF-16/32 NUL first', 'JSON parser does not support UTF-16 or UTF-32', d.decode, '\0a')
  expect_error('decode UTF-16/32 NUL second', 'JSON parser does not support UTF-16 or UTF-32', d.decode, 'a\0')
  expect_error('decode UTF-16/32 double NUL', 'JSON parser does not support UTF-16 or UTF-32', d.decode, '\0\0')
  expect_error('decode single NUL', 'Expected value but found T_END at character 1', d.decode, '\0')

  -- whitespace acceptance
  eq(d.decode(' \t\r\n true \n'), true, 'decode whitespace around value')
  eq(d.encode(d.decode('\n[1]\r')), '[1]', 'decode whitespace array')
  eq(d.decode('{"":"x"}')[''], 'x', 'decode empty string key')
  eq(d.decode('{"\\u0000":1}')[string.char(0)], 1, 'decode NUL key')

  -- arrays with array_mt
  local arr = d.decode('[1,2]')
  eq(getmetatable(arr), nil, 'default decoded array has no metatable')
  local da = json.new()
  da.decode_array_with_array_mt(true)
  local arr2 = da.decode('[1,2]')
  eq(getmetatable(arr2), da.array_mt, 'decoded array gets array_mt')
  eq(da.encode(arr2), '[1,2]', 'encoded array_mt array')
  local empty2 = da.decode('[]')
  eq(getmetatable(empty2), da.array_mt, 'decoded empty array gets array_mt')
  local nested = da.decode('{"a":[1],"b":[]}')
  eq(getmetatable(nested.a), da.array_mt, 'nested decoded array mt')
  eq(getmetatable(nested.b), da.array_mt, 'nested decoded empty array mt')
end

-- ===== keep buffer =====
do
  local kb = json.new()
  eq(kb.encode({ 1, 2, 3 }), '[1,2,3]', 'keep buffer initial encode')
  eq(kb.encode_keep_buffer(false), false, 'keep buffer disable')
  eq(kb.encode({ 1, 2, 3 }), '[1,2,3]', 'keep buffer local encode')
  eq(kb.encode('abc'), '"abc"', 'keep buffer local encode second')
  expect_error('keep buffer error after disable', 'Cannot serialise function: type not supported', kb.encode, print)
  eq(kb.encode({ 1, 2, 3 }), '[1,2,3]', 'keep buffer after error')
  eq(kb.encode_keep_buffer(true), true, 'keep buffer re-enable')
  eq(kb.encode({ 1, 2, 3 }), '[1,2,3]', 'keep buffer reused')
end
