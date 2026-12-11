// SPDX-License-Identifier: MPL-2.0
// Compile alongside the helper to exercise the exact C ABI used by Swift.
#include "NiaBridge.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

int main(void) {
    void *first = nia_core_new();
    assert(first);
    assert(nia_create_session(first, "ffi") == 0);
    const char *input = "NIA_FFI_MEMORY=survived; echo FFI_READY\n";
    assert(nia_send(first, "ffi", (const uint8_t *)input, strlen(input)) == 0);
    usleep(100000);
    nia_core_free(first);
    usleep(30000);
    void *second = nia_core_new();
    assert(second);
    assert(nia_open_session(second, "ffi") == 0);
    // Snapshot allocation/free must preserve the NIA1 ABI across IPC.
    size_t length = 0;
    uint8_t *snapshot = nia_screen_snapshot(second, "ffi", 0, &length);
    assert(snapshot && length > 4 && memcmp(snapshot, "NIA1", 4) == 0);
    nia_snapshot_free(snapshot, length);
    // The legacy search reads the saved stream instead of the service's grid.
    assert(nia_flush_pending(second) == 0);
    char *search = nia_find(second, "ffi", "{\"action\":\"start\",\"query\":\"FFI_READY\"}");
    int searched = 0;
    for (int attempt = 0; attempt < 100; ++attempt) {
        assert(search && !strstr(search, "\"error\""));
        searched = strstr(search, "\"highlights\"") != NULL && strstr(search, "\"total\":0") == NULL;
        nia_string_free(search);
        if (searched) break;
        usleep(10000);
        search = nia_find(second, "ffi", "{\"action\":\"poll\"}");
    }
    assert(searched);
    nia_string_free(nia_find(second, "ffi", "{\"action\":\"close\"}"));
    // The original shell must still accept commands and keep its memory.
    input = "test \"$NIA_FFI_MEMORY\" = survived && printf success > \"$NIA_FFI_RESULT\"\n";
    assert(nia_send(second, "ffi", (const uint8_t *)input, strlen(input)) == 0);
    int found = 0;
    for (int attempt = 0; attempt < 100; ++attempt) {
        FILE *result = fopen(getenv("NIA_FFI_RESULT"), "r");
        if (result) {
            char text[16] = {0};
            found = fread(text, 1, sizeof(text) - 1, result) == 7 && strcmp(text, "success") == 0;
            fclose(result);
        }
        if (found) break;
        usleep(10000);
    }
    assert(found);
    assert(nia_flush_pending(second) == 0);
    assert(nia_archive_session(second, "ffi") == 0);
    nia_core_free(second);
    puts("PASS service C ABI: create, send, reconnect, snapshot, flush, archive");
    return 0;
}
