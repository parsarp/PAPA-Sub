#include "llama.h"
#ifdef PAPA_CUDA
#include "ggml-backend.h"
#endif
#include <algorithm>
#include <iostream>
#include <string>

// One independent sentence per line. Only the parent process owns subtitle files.
int main(int argc, char **argv) {
    llama_backend_init();
    auto mp = llama_model_default_params();
#ifdef PAPA_CUDA
    // Never label a CPU fallback as a CUDA translation.
    auto *gpu = ggml_backend_dev_by_type(GGML_BACKEND_DEVICE_TYPE_GPU);
    if (!gpu) return 6;
    if (argc == 2 && std::string(argv[1]) == "--probe") {
        std::cout << "CUDA " << ggml_backend_dev_description(gpu) << std::endl;
        llama_backend_free();
        return 0;
    }
    mp.n_gpu_layers = 99;
#else
    mp.n_gpu_layers = 0;
#endif
    if (argc != 3) return 1;
    auto *model = llama_model_load_from_file(argv[1], mp);
    if (!model) return 2;
    auto cp = llama_context_default_params();
    cp.n_threads = cp.n_threads_batch = std::stoi(argv[2]);
    cp.n_ctx = 2048;
    cp.n_batch = 768;
    auto *ctx = llama_init_from_model(model, cp);
    if (!ctx) return 3;
    const auto *vocab = llama_model_get_vocab(model);
    auto *sampler = llama_sampler_init_greedy();
    auto *batch = llama_batch_ext_init(ctx);
    std::cout << "ready" << std::endl;
    std::string source;
    while (std::getline(std::cin, source)) {
        const auto prompt = "Translate this from English to Persian:\nEnglish: " + source + "\nPersian:";
        llama_token tokens[768];
        int count = llama_tokenize(vocab, prompt.data(), prompt.size(), tokens, 768, false, false);
        if (count <= 0) {
            std::cout << "split" << std::endl;
            continue;
        }
        llama_memory_clear(llama_get_memory(ctx), false);
        llama_sampler_reset(sampler);
        std::string output;
        bool complete = false;
        int limit = std::min(1024, 4 * count + 32);
        llama_pos pos = 0;
        for (int step = 0; step < limit; ++step) {
            llama_batch_ext_clear(batch);
            for (int i = 0; i < count; ++i) {
                auto idx = llama_batch_ext_add_token(batch, 0, tokens[i]);
                llama_batch_ext_set_pos(batch, idx, &pos);
                ++pos;
            }
            llama_batch_ext_set_output_logits(batch, count - 1, true);
            if (llama_process(ctx, LLAMA_PROCESS_TYPE_DECODE, batch)) return 4;
            const auto token = llama_sampler_sample(sampler, ctx, -1);
            if (llama_vocab_is_eog(vocab, token)) {
                complete = true;
                break;
            }
            char buf[1024];
            int n = llama_token_to_piece(vocab, token, buf, sizeof(buf), 0, false);
            if (n < 0) return 5;
            output.append(buf, n);
            tokens[0] = token;
            count = 1;
            // Let the parent check cancellation even for long translations.
            if (step % 4 == 0) std::cout << "." << std::endl;
        }
        std::replace(output.begin(), output.end(), '\n', ' ');
        std::replace(output.begin(), output.end(), '\r', ' ');
        std::cout << (complete ? "=" + output : "split") << std::endl;
    }
    llama_batch_ext_free(batch);
    llama_sampler_free(sampler);
    llama_free(ctx);
    llama_model_free(model);
    llama_backend_free();
}
