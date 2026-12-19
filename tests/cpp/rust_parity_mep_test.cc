#include "mep/mep_message.h"
#include "rust/mep_json_rs.h"

#include <algorithm>
#include <catch2/catch_test_macros.hpp>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <limits>
#include <string>
#include <string_view>
#include <vector>

namespace
{
constexpr uint32_t MAX_MESSAGE_SIZE = 4u * 1024u * 1024u;

std::filesystem::path fixture_root()
{
    std::vector<std::filesystem::path> starts;
    starts.push_back(std::filesystem::path(__FILE__).parent_path());
    starts.push_back(std::filesystem::current_path());

    for (auto base : starts)
    {
        std::error_code ec;
        base = std::filesystem::weakly_canonical(std::filesystem::absolute(base, ec), ec);
        if (ec) continue;
        for (int i = 0; i < 12; ++i)
        {
            if (std::filesystem::exists(base / "tests" / "cpp" / "mep_router_test.cc")) return base / "tests" / "fixtures" / "rust_parity" / "mep";
            if (base == base.parent_path()) break;
            base = base.parent_path();
        }
    }
    return {};
}

std::vector<uint8_t> read_bin(const std::filesystem::path& path)
{
    REQUIRE_FALSE(path.empty());
    std::ifstream f(path, std::ios::binary);
    REQUIRE(f.good());
    f.seekg(0, std::ios::end);
    const auto size = static_cast<size_t>(f.tellg());
    f.seekg(0, std::ios::beg);
    std::vector<uint8_t> data(size);
    if (size > 0) f.read(reinterpret_cast<char*>(data.data()), static_cast<std::streamsize>(size));
    REQUIRE(f.good());
    return data;
}

std::string read_text(const std::filesystem::path& path)
{
    const auto bytes = read_bin(path);
    return std::string(bytes.begin(), bytes.end());
}

std::vector<std::filesystem::path> sorted_entries(const std::filesystem::path& dir, const std::string& extension)
{
    REQUIRE(std::filesystem::exists(dir));
    std::vector<std::filesystem::path> entries;
    for (const auto& entry : std::filesystem::directory_iterator(dir))
    {
        if (!entry.is_regular_file()) continue;
        if (entry.path().extension() == extension) entries.push_back(entry.path());
    }
    std::sort(entries.begin(), entries.end());
    return entries;
}

void require_bytes_equal(const std::vector<uint8_t>& actual, const std::vector<uint8_t>& expected, const std::string& label)
{
    INFO(label);
    REQUIRE(actual.size() == expected.size());
    for (size_t i = 0; i < actual.size(); ++i)
    {
        if (actual[i] != expected[i]) FAIL("byte mismatch at offset " << i);
    }
}

void require_bytes_equal(const std::string& actual, const std::string& expected, const std::string& label)
{
    INFO(label);
    REQUIRE(actual.size() == expected.size());
    for (size_t i = 0; i < actual.size(); ++i)
    {
        if (actual[i] != expected[i]) FAIL("byte mismatch at offset " << i);
    }
}

struct rust_buffer
{
    uint8_t* data = nullptr;
    size_t len = 0;

    rust_buffer() = default;
    rust_buffer(const rust_buffer&) = delete;
    rust_buffer& operator=(const rust_buffer&) = delete;
    ~rust_buffer()
    {
        if (data != nullptr) m_mep_free(data, len);
    }

    std::string text() const
    {
        return { reinterpret_cast<const char*>(data), len };
    }

    std::vector<uint8_t> bytes() const
    {
        return { data, data + len };
    }
};

nlohmann::json parse_json(const std::string& text)
{
    return nlohmann::json::parse(text);
}

nlohmann::json parse_json(const rust_buffer& buf)
{
    return nlohmann::json::parse(reinterpret_cast<const char*>(buf.data), reinterpret_cast<const char*>(buf.data) + buf.len);
}

const uint8_t* as_u8(const std::string& s)
{
    return reinterpret_cast<const uint8_t*>(s.data());
}

int32_t json_to_msgpack(const std::string& json, rust_buffer& out)
{
    char err[128] = {};
    return m_mep_json_to_msgpack(as_u8(json), json.size(), &out.data, &out.len, err, sizeof(err));
}

int32_t msgpack_to_json(const std::vector<uint8_t>& payload, rust_buffer& out)
{
    char err[128] = {};
    const uint8_t* data = payload.empty() ? nullptr : payload.data();
    return m_mep_msgpack_to_json(data, payload.size(), &out.data, &out.len, err, sizeof(err));
}

int32_t parse_frame(const std::vector<uint8_t>& frame, uint32_t max_size, rust_buffer& out)
{
    char err[128] = {};
    const uint8_t* data = frame.empty() ? nullptr : frame.data();
    return m_mep_parse_frame(data, frame.size(), max_size, &out.data, &out.len, err, sizeof(err));
}

int32_t serialize_frame(const std::vector<uint8_t>& payload, rust_buffer& out)
{
    char err[128] = {};
    const uint8_t* data = payload.empty() ? nullptr : payload.data();
    return m_mep_serialize_frame(data, payload.size(), &out.data, &out.len, err, sizeof(err));
}

int32_t parse_frame_header(const std::vector<uint8_t>& header, uint32_t max_size, uint32_t& out_len)
{
    char err[128] = {};
    const uint8_t* data = header.empty() ? nullptr : header.data();
    return m_mep_parse_frame_header(data, header.size(), max_size, &out_len, err, sizeof(err));
}

int32_t write_frame_header(uint32_t payload_len, uint8_t (&header)[4])
{
    char err[128] = {};
    return m_mep_write_frame_header(payload_len, header, sizeof(header), err, sizeof(err));
}

struct request_fields
{
    rust_buffer id;
    rust_buffer method;
    rust_buffer params;
};

int32_t request_from_json_text(const std::string& json, request_fields& out)
{
    char err[128] = {};
    return m_mep_request_from_json_text(as_u8(json), json.size(), &out.id.data, &out.id.len, &out.method.data, &out.method.len, &out.params.data, &out.params.len, err,
                                        sizeof(err));
}

int32_t request_to_json_text(const request_fields& fields, rust_buffer& out)
{
    char err[128] = {};
    return m_mep_request_to_json_text(fields.id.data, fields.id.len, fields.method.data, fields.method.len, fields.params.data, fields.params.len, &out.data, &out.len, err,
                                      sizeof(err));
}

int32_t response_to_json_text(const std::string& id, const std::string& result_json, const std::string& error, bool has_error, rust_buffer& out)
{
    char err[128] = {};
    return m_mep_response_to_json_text(as_u8(id), id.size(), as_u8(result_json), result_json.size(), has_error ? as_u8(error) : nullptr, has_error ? error.size() : 0,
                                       has_error ? 1 : 0, &out.data, &out.len, err, sizeof(err));
}

struct wire_request
{
    rust_buffer id;
    rust_buffer method;
    rust_buffer params_msgpack;
    int32_t malformed = 0;
};

int32_t decode_request_msgpack(const std::vector<uint8_t>& payload, wire_request& out)
{
    char err[128] = {};
    out.malformed = 0;
    const uint8_t* data = payload.empty() ? nullptr : payload.data();
    return m_mep_decode_request_msgpack(data, payload.size(), &out.id.data, &out.id.len, &out.method.data, &out.method.len, &out.params_msgpack.data, &out.params_msgpack.len,
                                        &out.malformed, err, sizeof(err));
}

int32_t encode_response_msgpack(const std::string& id, const std::vector<uint8_t>& result_msgpack, const std::string& error, bool has_error, rust_buffer& out)
{
    char err[128] = {};
    const uint8_t* result_data = result_msgpack.empty() ? nullptr : result_msgpack.data();
    return m_mep_encode_response_msgpack(as_u8(id), id.size(), result_data, result_msgpack.size(), has_error ? as_u8(error) : nullptr, has_error ? error.size() : 0,
                                         has_error ? 1 : 0, &out.data, &out.len, err, sizeof(err));
}
} // namespace

TEST_CASE("rust_parity/mep", "[rust_parity][mep]")
{
    const auto root = fixture_root();
    REQUIRE_FALSE(root.empty());
    REQUIRE(std::filesystem::exists(root));

    SECTION("codec JSON <-> msgpack <-> frame goldens match nlohmann")
    {
        const auto dir = root / "codec";
        const auto inputs = sorted_entries(dir, ".json");
        REQUIRE_FALSE(inputs.empty());

        for (const auto& json_path : inputs)
        {
            const auto stem = json_path.stem().string();
            const auto json_text = read_text(json_path);
            const auto expected_mp = read_bin(dir / (stem + ".mp"));
            const auto expected_frame = read_bin(dir / (stem + ".frame"));
            const bool is_binary = stem.rfind("binary_", 0) == 0;
            const auto expected_json = parse_json(json_text);

            if (!is_binary)
            {
                rust_buffer encoded;
                REQUIRE(json_to_msgpack(json_text, encoded) == 0);
                require_bytes_equal(encoded.bytes(), expected_mp, "json_to_msgpack " + stem);
            }

            rust_buffer decoded_json;
            REQUIRE(msgpack_to_json(expected_mp, decoded_json) == 0);
            REQUIRE(parse_json(decoded_json) == expected_json);

            if (!is_binary)
            {
                rust_buffer reencoded;
                REQUIRE(json_to_msgpack(decoded_json.text(), reencoded) == 0);
                require_bytes_equal(reencoded.bytes(), expected_mp, "msgpack roundtrip " + stem);
            }

            rust_buffer parsed_payload;
            REQUIRE(parse_frame(expected_frame, MAX_MESSAGE_SIZE, parsed_payload) == 0);
            require_bytes_equal(parsed_payload.bytes(), expected_mp, "parse_frame " + stem);

            rust_buffer serialized;
            REQUIRE(serialize_frame(expected_mp, serialized) == 0);
            require_bytes_equal(serialized.bytes(), expected_frame, "serialize_frame " + stem);
        }
    }

    SECTION("invalid msgpack payloads are rejected")
    {
        const auto dir = root / "codec_invalid";
        const auto inputs = sorted_entries(dir, ".mp");
        REQUIRE_FALSE(inputs.empty());
        for (const auto& path : inputs)
        {
            const auto input = read_bin(path);
            rust_buffer out;
            const auto status = msgpack_to_json(input, out);
            INFO(path.filename().string());
            CHECK(status != 0);
            CHECK(out.data == nullptr);
        }
    }

    SECTION("invalid frames and header boundary vectors")
    {
        const auto dir = root / "frames";
        for (const auto& path : sorted_entries(dir / "invalid", ".frame"))
        {
            const auto input = read_bin(path);
            rust_buffer out;
            INFO(path.filename().string());
            CHECK(parse_frame(input, MAX_MESSAGE_SIZE, out) != 0);
            CHECK(out.data == nullptr);
        }

        uint32_t length = 0;
        REQUIRE(parse_frame_header(read_bin(dir / "header_max_ok.bin"), MAX_MESSAGE_SIZE, length) == 0);
        CHECK(length == MAX_MESSAGE_SIZE);
        CHECK(parse_frame_header(read_bin(dir / "header_max_plus_one.bin"), MAX_MESSAGE_SIZE, length) != 0);
        CHECK(parse_frame_header(read_bin(dir / "header_zero.bin"), MAX_MESSAGE_SIZE, length) != 0);
        CHECK(parse_frame_header(read_bin(dir / "header_u32_max.bin"), MAX_MESSAGE_SIZE, length) != 0);
        REQUIRE(parse_frame_header(read_bin(dir / "header_len_1.bin"), MAX_MESSAGE_SIZE, length) == 0);
        CHECK(length == 1);

        const uint8_t short_header[3] = { 1, 0, 0 };
        uint32_t short_length = 0;
        char err[128] = {};
        CHECK(m_mep_parse_frame_header(short_header, sizeof(short_header), MAX_MESSAGE_SIZE, &short_length, err, sizeof(err)) != 0);
        CHECK(short_length == 0);

        uint8_t header[4] = {};
        REQUIRE(write_frame_header(0, header) == 0);
        require_bytes_equal(std::vector<uint8_t>(header, header + 4), read_bin(dir / "serialize_empty.frame"), "write_frame_header empty");

        rust_buffer serialized;
        REQUIRE(serialize_frame({}, serialized) == 0);
        require_bytes_equal(serialized.bytes(), read_bin(dir / "serialize_empty.frame"), "serialize_frame empty");
    }

    SECTION("invalid JSON texts are rejected")
    {
        for (const auto& path : sorted_entries(root / "json_invalid", ".json"))
        {
            const auto text = read_text(path);
            rust_buffer out;
            INFO(path.filename().string());
            CHECK(json_to_msgpack(text, out) != 0);
            CHECK(out.data == nullptr);
        }
        for (const auto& path : sorted_entries(root / "request_json_invalid", ".json"))
        {
            const auto text = read_text(path);
            request_fields fields;
            INFO(path.filename().string());
            CHECK(request_from_json_text(text, fields) != 0);
            CHECK(fields.id.data == nullptr);
            CHECK(fields.method.data == nullptr);
            CHECK(fields.params.data == nullptr);
        }
    }

    SECTION("request conversion goldens (public API and Rust helpers)")
    {
        const auto dir = root / "messages" / "requests";
        const auto inputs = sorted_entries(dir, ".json");
        REQUIRE_FALSE(inputs.empty());
        int valid_count = 0;
        int reject_count = 0;

        for (const auto& json_path : inputs)
        {
            const auto stem = json_path.stem().string();
            const auto text = read_text(json_path);
            const auto input = parse_json(text);
            const bool rejected = std::filesystem::exists(dir / (stem + ".reject"));
            INFO(stem);

            const auto maybe_request = mep::request_t::from_json(input);
            request_fields fields;
            const auto helper_status = request_from_json_text(text, fields);

            if (rejected)
            {
                CHECK_FALSE(maybe_request.has_value());
                CHECK(helper_status != 0);
                CHECK(fields.id.data == nullptr);
                CHECK(fields.method.data == nullptr);
                CHECK(fields.params.data == nullptr);
                ++reject_count;
                continue;
            }

            REQUIRE(maybe_request.has_value());
            REQUIRE(helper_status == 0);
            const auto request = *maybe_request;
            const auto out_bytes = read_text(dir / (stem + ".out"));
            require_bytes_equal(request.to_json().dump(), out_bytes, "request to_json " + stem);

            const auto expected_mp = read_bin(dir / (stem + ".mp"));
            require_bytes_equal(nlohmann::json::to_msgpack(request.to_json()), expected_mp, "request nlohmann msgpack " + stem);

            rust_buffer frame_out;
            REQUIRE(serialize_frame(expected_mp, frame_out) == 0);
            require_bytes_equal(frame_out.bytes(), read_bin(dir / (stem + ".frame")), "request frame " + stem);

            REQUIRE(fields.id.text() == request.id);
            REQUIRE(fields.method.text() == request.method);
            CHECK(parse_json(fields.params) == request.params);

            rust_buffer rebuilt;
            REQUIRE(request_to_json_text(fields, rebuilt) == 0);
            CHECK(parse_json(rebuilt) == request.to_json());
            rust_buffer rebuilt_mp;
            REQUIRE(json_to_msgpack(rebuilt.text(), rebuilt_mp) == 0);
            require_bytes_equal(rebuilt_mp.bytes(), expected_mp, "request rebuilt msgpack " + stem);

            wire_request wire;
            REQUIRE(decode_request_msgpack(expected_mp, wire) == 0);
            CHECK(wire.malformed == 0);
            CHECK(wire.id.text() == request.id);
            CHECK(wire.method.text() == request.method);
            CHECK(nlohmann::json::from_msgpack(wire.params_msgpack.data, wire.params_msgpack.data + wire.params_msgpack.len) == request.params);
            ++valid_count;
        }

        CHECK(valid_count >= 10);
        CHECK(reject_count >= 10);
    }

    SECTION("response conversion goldens (public API and Rust helpers)")
    {
        const auto dir = root / "messages" / "responses";
        const auto inputs = sorted_entries(dir, ".json");
        REQUIRE_FALSE(inputs.empty());
        int count = 0;

        for (const auto& input_path : inputs)
        {
            const auto name = input_path.filename().string();
            const auto suffix = std::string(".in.json");
            REQUIRE(name.size() > suffix.size());
            const auto stem = name.substr(0, name.size() - suffix.size());
            const auto desc = parse_json(read_text(input_path));
            INFO(stem);

            mep::response_t response;
            response.id = desc["id"].get<std::string>();
            response.result = desc["result"];
            if (desc["error"].is_string()) response.error = desc["error"].get<std::string>();

            const auto out_bytes = read_text(dir / (stem + ".out"));
            require_bytes_equal(response.to_json().dump(), out_bytes, "response to_json " + stem);

            const auto expected_mp = read_bin(dir / (stem + ".mp"));
            require_bytes_equal(nlohmann::json::to_msgpack(response.to_json()), expected_mp, "response nlohmann msgpack " + stem);

            rust_buffer text_out;
            const bool has_error = response.error.has_value();
            const auto result_text = response.result.dump();
            const auto error_text = has_error ? *response.error : std::string();
            REQUIRE(response_to_json_text(response.id, result_text, error_text, has_error, text_out) == 0);
            CHECK(parse_json(text_out) == response.to_json());

            rust_buffer text_mp;
            REQUIRE(json_to_msgpack(text_out.text(), text_mp) == 0);
            require_bytes_equal(text_mp.bytes(), expected_mp, "response rebuilt msgpack " + stem);

            const auto result_mp = nlohmann::json::to_msgpack(response.result);
            rust_buffer wire_out;
            REQUIRE(encode_response_msgpack(response.id, result_mp, error_text, has_error, wire_out) == 0);
            require_bytes_equal(wire_out.bytes(), expected_mp, "response wire msgpack " + stem);
            ++count;
        }

        CHECK(count >= 20);

        const auto result_null = nlohmann::json::to_msgpack(nlohmann::json(nullptr));
        rust_buffer invalid_out;
        REQUIRE(encode_response_msgpack("", result_null, "invalid msgpack", true, invalid_out) == 0);
        require_bytes_equal(invalid_out.bytes(), read_bin(dir / "err_invalid_msgpack.mp"), "invalid msgpack response bytes");
        rust_buffer malformed_out;
        REQUIRE(encode_response_msgpack("", result_null, "malformed request", true, malformed_out) == 0);
        require_bytes_equal(malformed_out.bytes(), read_bin(dir / "err_malformed_request.mp"), "malformed request response bytes");
    }

    SECTION("wire request decode branches preserve invalid msgpack vs malformed request")
    {
        const auto root_dir = root / "messages" / "responses";
        const auto valid_mp = read_bin(root_dir / "err_unknown_method.mp"); // valid response object (not a request)

        wire_request parsed;
        REQUIRE(decode_request_msgpack(valid_mp, parsed) == 0);
        CHECK(parsed.malformed == 1);
        CHECK(parsed.id.data == nullptr);
        CHECK(parsed.method.data == nullptr);
        CHECK(parsed.params_msgpack.data == nullptr);

        for (const auto& path : sorted_entries(root / "messages" / "requests", ".json"))
        {
            if (!std::filesystem::exists(path.parent_path() / (path.stem().string() + ".reject"))) continue;
            const auto payload = nlohmann::json::to_msgpack(parse_json(read_text(path)));
            INFO(path.filename().string());
            CHECK(decode_request_msgpack(payload, parsed) == 0);
            CHECK(parsed.malformed == 1);
        }
        {
            wire_request binary_req;
            CHECK(decode_request_msgpack(read_bin(root / "codec" / "binary_bin8.mp"), binary_req) == 0);
            CHECK(binary_req.malformed == 1);
        }

        const std::vector<uint8_t> invalid_mp = { 0xC1, 0xC1 };
        CHECK(decode_request_msgpack(invalid_mp, parsed) != 0);

        // Valid outer map but invalid nested params must be rejected as invalid msgpack.
        std::string request_text = R"({"id":"1","method":"m","params":null})";
        rust_buffer valid_encoded;
        REQUIRE(json_to_msgpack(request_text, valid_encoded) == 0);
        auto nested_bad = valid_encoded.bytes();
        REQUIRE(nested_bad.size() >= 2);
        nested_bad.back() = 0xC1; // replace trailing null payload with reserved byte
        CHECK(decode_request_msgpack(nested_bad, parsed) != 0);

        // params absent defaults to msgpack null.
        const std::string no_params = R"({"id":"missing-params","method":"plugin.list"})";
        rust_buffer encoded;
        REQUIRE(json_to_msgpack(no_params, encoded) == 0);
        REQUIRE(decode_request_msgpack(encoded.bytes(), parsed) == 0);
        CHECK(parsed.malformed == 0);
        CHECK(parsed.id.text() == "missing-params");
        CHECK(parsed.method.text() == "plugin.list");
        CHECK(parsed.params_msgpack.bytes() == std::vector<uint8_t>{ 0xC0 });

        // Duplicate keys keep the last value, matching nlohmann SAX behavior.
        const std::vector<uint8_t> duplicate = {
            0x83, 0xA2, 'i', 'd', 0xA1, 'a', 0xA2, 'i', 'd', 0xA1, 'b', 0xA6, 'm', 'e', 't', 'h', 'o', 'd', 0xA1, 'm',
        };
        REQUIRE(decode_request_msgpack(duplicate, parsed) == 0);
        CHECK(parsed.malformed == 0);
        CHECK(parsed.id.text() == "b");
        CHECK(parsed.method.text() == "m");
        CHECK(parsed.params_msgpack.bytes() == std::vector<uint8_t>{ 0xC0 });

        // Binary params are preserved as raw msgpack for nlohmann.
        const std::vector<uint8_t> binary_params = {
            0x83, 0xA2, 'i', 'd', 0xA1, '1', 0xA6, 'm', 'e', 't', 'h', 'o', 'd', 0xA1, 'm', 0xA6, 'p', 'a', 'r', 'a', 'm', 's', 0xC4, 0x02, 0x01, 0x02,
        };
        REQUIRE(decode_request_msgpack(binary_params, parsed) == 0);
        CHECK(parsed.malformed == 0);
        const auto decoded_binary = nlohmann::json::from_msgpack(parsed.params_msgpack.data, parsed.params_msgpack.data + parsed.params_msgpack.len);
        CHECK(decoded_binary.is_binary());
    }
}
