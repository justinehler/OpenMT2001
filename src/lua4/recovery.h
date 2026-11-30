/* Warning/recovery boundaries recovered from 4d5230/4d5290/4d5d00.
 * All nested Lua calls remain on the C side of the Rust callback boundary. */
#include "luadebug.h"
#include <stdio.h>
extern void openmt_lua4_warning(const unsigned char *, size_t);
extern int32_t openmt_lua4_ftol(double value);
extern void openmt_lua4_older_era_notice(void);

/* Diagnostics belong to this VM, including nested includes and dispatches.
 * Bound both message count and bytes so a long game cannot grow this record. */
static void script_warning(mt4_runtime *runtime, const char *message) {
    if (runtime->warning_count < 8) {
        size_t length = strlen(message);
        char *target = runtime->warnings[runtime->warning_count];
        if (length >= sizeof(runtime->warnings[0])) length = sizeof(runtime->warnings[0]) - 1;
        memcpy(target, message, length);
        target[length] = 0;
    }
    if (runtime->warning_count != UINT64_MAX) ++runtime->warning_count;
    openmt_lua4_warning((const unsigned char *)message, strlen(message));
}
/* Older no-argument era handlers cannot observe the later bypass argument.
 * Keep their closure and all simulation writes; suppress only presentation at
 * the host boundary. Lua4 treats every supplied number, including zero, true.
 * No wrapper closure changes the event identity stored in continuations. */
static int compatible_event_call(mt4_runtime *runtime, lua_State *L, int arguments, int results) {
    int saved = runtime->silent_era, status, i;
    int function = lua_gettop(L) - arguments;
    Closure *closure = lua_type(L, function) == LUA_TFUNCTION
        ? (Closure *)lua_topointer(L, function) : NULL;
    if (arguments > 0 && lua_type(L, function + 1) != LUA_TNIL &&
        closure && !closure->isC && closure->f.l->numparams == 0) {
        for (i = 1940; i <= 1980; i += 10) {
            char name[40];
            snprintf(name, sizeof(name), "EVENT_BusinessIntro%d", i);
            lua_getglobal(L, name);
            if (lua_equal(L, function, -1)) runtime->silent_era = 1;
            lua_pop(L, 1);
        }
    }
    status = lua_call(L, arguments, results);
    runtime->silent_era = saved;
    return status;
}
static int script_alert(lua_State *L) {
    /* 4d5230 accepts numbers as strings, ignores all other first arguments. */
    mt4_runtime *runtime = (mt4_runtime *)lua_touserdata(L, -1);
    const char *message = lua_tostring(L, 1);
    if (message) script_warning(runtime, message);
    return 0;
}
static int script_error_message(lua_State *L) {
    mt4_runtime *runtime = (mt4_runtime *)lua_touserdata(L, -1);
    lua_Debug frame;
    char location[128];
    if (lua_isstring(L, 1))
        copy_error(runtime, lua_tostring(L, 1), lua_strlen(L, 1));
    lua_getglobal(L, "_ALERT");
    if (lua_type(L, -1) != LUA_TFUNCTION) return 0;
    lua_pushstring(L, "error: ");
    lua_pushvalue(L, 1);
    if (lua_getstack(L, 1, &frame) && lua_getinfo(L, "Sl", &frame) && frame.currentline > 0) {
        snprintf(location, sizeof(location), "\n  <%.70s: line %d>", frame.short_src, frame.currentline);
        lua_pushstring(L, location);
        lua_concat(L, 2);
    }
    lua_pushstring(L, "\n");
    lua_concat(L, 3);
    lua_rawcall(L, 1, 0);
    return 0;
}
static void missing_event(mt4_runtime *runtime, lua_State *L, const char *name) {
    lua_pushstring(L, "Unable to find event function for ");
    lua_pushstring(L, name);
    lua_concat(L, 2);
    script_warning(runtime, lua_tostring(L, -1));
    lua_pop(L, 1);
}
/* The optional initializer restores its saved top even after a failed call.
 * The body retains a second function underneath the protected invocation:
 * 505a70 removes the failed invocation, leaving that function for tonumber
 * (zero), rather than a fabricated successful nil result. 4d5d00 then restores
 * the saved top. Do not roll back script/host side effects. */
static int schedule_named_event(mt4_runtime *runtime, lua_State *L, int32_t argument, int32_t *delay) {
    int top = lua_gettop(L), reference = -1;
    if (runtime->session_ended) return -1;
    lua_pushstring(L, "EVENTINITIALISE_");
    lua_pushvalue(L, 1);
    lua_concat(L, 2);
    lua_getglobal(L, lua_tostring(L, -1));
    if (lua_type(L, -1) == LUA_TFUNCTION) {
        lua_pushnumber(L, argument);
        lua_call(L, 1, 0);
    }
    lua_settop(L, top);
    if (runtime->session_ended) return -1;
    lua_pushstring(L, "EVENT_");
    lua_pushvalue(L, 1);
    lua_concat(L, 2);
    lua_getglobal(L, lua_tostring(L, -1));
    lua_remove(L, -2);
    if (lua_type(L, -1) != LUA_TFUNCTION) {
        missing_event(runtime, L, lua_tostring(L, 1));
        lua_settop(L, top);
        return -1;
    }
    if (*delay == 0) {
        lua_pushvalue(L, -1);
        lua_pushnumber(L, argument);
        compatible_event_call(runtime, L, 1, 1);
        if (runtime->session_ended) { lua_settop(L, top); return -1; }
        *delay = openmt_lua4_ftol(lua_tonumber(L, -1));
        lua_pop(L, 1);
    }
    if (*delay != 0) reference = lua_ref(L, 0);
    lua_settop(L, top);
    return reference;
}
