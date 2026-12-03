#include <ctranslate2/translator.h>
#include <sentencepiece_processor.h>

#include <cstdint>
#include <iostream>
#include <stdexcept>
#include <string>
#include <vector>

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

namespace {

constexpr uint32_t max_items = 32768;
constexpr uint32_t max_bytes = 4 * 1024 * 1024;

uint32_t read_uint() {
    unsigned char bytes[4];
    if (!std::cin.read(reinterpret_cast<char*>(bytes), sizeof(bytes)))
        throw std::runtime_error("Incomplete CTranslate2 frame");
    return uint32_t(bytes[0]) | (uint32_t(bytes[1]) << 8)
        | (uint32_t(bytes[2]) << 16) | (uint32_t(bytes[3]) << 24);
}

void write_uint(uint32_t value) {
    const unsigned char bytes[] = {
        static_cast<unsigned char>(value), static_cast<unsigned char>(value >> 8),
        static_cast<unsigned char>(value >> 16), static_cast<unsigned char>(value >> 24)
    };
    std::cout.write(reinterpret_cast<const char*>(bytes), sizeof(bytes));
}

std::string read_text(uint32_t& remaining) {
    const auto size = read_uint();
    if (size > remaining)
        throw std::runtime_error("CTranslate2 frame exceeds its size limit");
    remaining -= size;
    std::string text(size, '\0');
    if (!std::cin.read(text.data(), size))
        throw std::runtime_error("Incomplete CTranslate2 text");
    return text;
}

void check(const sentencepiece::util::Status& status) {
    if (!status.ok())
        throw std::runtime_error(status.ToString());
}

}  // namespace

int main(int argc, char** argv) {
    try {
#ifdef _WIN32
        _setmode(_fileno(stdin), _O_BINARY);
        _setmode(_fileno(stdout), _O_BINARY);
#endif
        if (argc != 2)
            throw std::runtime_error("Expected the CPU thread count");
        const auto threads = std::stoi(argv[1]);
        if (threads < 1 || threads > 4)
            throw std::runtime_error("Invalid CPU thread count");

        sentencepiece::SentencePieceProcessor source, target;
        check(source.Load("src.spm.model"));
        check(target.Load("tgt.spm.model"));
        ctranslate2::models::ModelLoader loader(".");
        loader.device = ctranslate2::Device::CPU;
        loader.compute_type = ctranslate2::ComputeType::INT8;
        ctranslate2::ReplicaPoolConfig config;
        config.num_threads_per_replica = threads;
        ctranslate2::Translator translator(loader, config);

        ctranslate2::TranslationOptions options;
        options.beam_size = 5;
        options.max_decoding_length = 256;
        std::cout.write("RCT1", 4).flush();
        for (int op; (op = std::cin.get()) != EOF;) {
            const auto count = read_uint();
            if (count > max_items || (op != 'T' && op != 'C'))
                throw std::runtime_error("Invalid CTranslate2 frame");
            auto remaining = max_bytes;
            std::vector<std::vector<std::string>> tokens(count);
            for (auto& pieces : tokens)
                check(source.Encode(read_text(remaining), &pieces));
            if (op == 'C') {
                uint32_t total = 0;
                for (const auto& pieces : tokens)
                    total += pieces.size();
                write_uint(total);
            } else {
                const auto results = translator.translate_batch(tokens, options, 32);
                write_uint(results.size());
                auto output_remaining = max_bytes;
                for (const auto& result : results) {
                    std::string text;
                    check(target.Decode(result.hypotheses.at(0), &text));
                    if (text.size() > output_remaining)
                        throw std::runtime_error("CTranslate2 output exceeds its size limit");
                    output_remaining -= text.size();
                    write_uint(text.size());
                    std::cout.write(text.data(), text.size());
                }
            }
            std::cout.flush();
        }
    } catch (const std::exception& error) {
        std::cerr << "CTranslate2: " << error.what() << '\n';
        return 1;
    }
}
