// SPDX-FileCopyrightText: 2026 Jay Taylor (https://github.com/otmof-ops/cigar-script)
// SPDX-License-Identifier: FSL-1.1-ALv2
// launch: start one program for run.py and say what it used.
//
//   launch [-c CPU] [-u UID -g GID] [-i FILE] [-o FILE] [-e FILE] [-E NAME=VALUE]... [-n COUNT] [-r REPORT]
//          [-x] [-m] [-T GAPS -C CPU] -- PROGRAM [ARGUMENT]...
//
// The program's environment is exactly the -E entries. Its standard input, output and error are the files
// given (/dev/null without one). For each of COUNT runs one line goes to REPORT, tab-separated:
//   wall_ns  user_us  system_us  peak_kb  minor_faults  major_faults  status
// wall is the monotonic clock from just before the fork until the child is reaped; the rest is `wait4`'s.
//
// Why a launcher: a child's peak memory by `wait4` is at least what its parent held when it forked. Python
// holds tens of megabytes; this program is static and holds well under one, so the floor it leaves under
// every reading is small, the same for every side, and measured (run.py's `floor`).
//
//   -c CPU   the program runs on this CPU only (set in the child, before the exec)
//   -u, -g   the child runs as this user and group: for a run started under `sudo perf stat`
//   -x       no fork: this process becomes the program. Under `perf stat` the count is then the program's
//            and a few thousand instructions of this file, with no second process in it
//   -m       what the program holds as it ends, two columns more: its own memory (`RssAnon`), and pages of
//            files, its own among them (`RssFile`), in kB. It is stopped at its exit to be read (ptrace), so
//            its wall time is not one to use
//   -T GAPS  the tail: the program's standard output is a pipe this process reads without sleeping, on the
//            CPU given by -C. The time between one line's arrival and the next goes to GAPS, in nanoseconds,
//            one a line; what was read still goes to the -o file, so the output is checked like any other
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <grp.h>
#include <sched.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ptrace.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static void die(const char *what) {
    fprintf(stderr, "launch: %s: %s\n", what, strerror(errno));
    exit(127);
}

static int64_t now_ns(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (int64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static void pin(int cpu) {
    cpu_set_t set;
    CPU_ZERO(&set);
    CPU_SET(cpu, &set);
    if (sched_setaffinity(0, sizeof set, &set) != 0) die("sched_setaffinity");
}

static void redirect(const char *path, int fd, int flags) {
    int file = open(path ? path : "/dev/null", flags, 0644);
    if (file < 0) die(path ? path : "/dev/null");
    if (dup2(file, fd) < 0) die("dup2");
    if (file != fd) close(file);
}

/* The figure of a line of /proc/PID/status, in kB: -1 where there is none. */
static long held(pid_t child, const char *name) {
    char path[64], line[256];
    long kb = -1;
    snprintf(path, sizeof path, "/proc/%d/status", (int)child);
    FILE *file = fopen(path, "r");
    if (!file) return -1;
    while (fgets(line, sizeof line, file)) {
        if (strncmp(line, name, strlen(name)) == 0) kb = atol(line + strlen(name));
    }
    fclose(file);
    return kb;
}

/* Lets a traced child run to its exit, and reads what it holds there. A signal that comes to it is handed on. */
static void at_its_exit(pid_t child, long *anon, long *file) {
    int status;
    if (waitpid(child, &status, 0) < 0 || !WIFSTOPPED(status)) die("the traced program");
    if (ptrace(PTRACE_SETOPTIONS, child, 0, PTRACE_O_TRACEEXIT) != 0) die("ptrace");
    int signal = 0;
    for (;;) {
        if (ptrace(PTRACE_CONT, child, 0, signal) != 0) die("ptrace");
        if (waitpid(child, &status, 0) < 0 || !WIFSTOPPED(status)) die("the traced program");
        if (status >> 8 == (SIGTRAP | (PTRACE_EVENT_EXIT << 8))) break;
        signal = WSTOPSIG(status);
    }
    *anon = held(child, "RssAnon:");
    *file = held(child, "RssFile:");
    if (ptrace(PTRACE_DETACH, child, 0, 0) != 0) die("ptrace");
}

int main(int argc, char **argv) {
    int cpu = -1, reader_cpu = -1, count = 1, in_place = 0, memory = 0;
    long uid = -1, gid = -1;
    const char *in = NULL, *out = NULL, *err = NULL, *report = NULL, *gaps = NULL;
    char *environment[256];
    int entries = 0;
    int opt;
    while ((opt = getopt(argc, argv, "+c:C:u:g:i:o:e:E:n:r:T:xm")) != -1) {
        switch (opt) {
        case 'c': cpu = atoi(optarg); break;
        case 'C': reader_cpu = atoi(optarg); break;
        case 'u': uid = atol(optarg); break;
        case 'g': gid = atol(optarg); break;
        case 'i': in = optarg; break;
        case 'o': out = optarg; break;
        case 'e': err = optarg; break;
        case 'E':
            if (entries >= 255) {
                fprintf(stderr, "launch: too many -E\n");
                return 127;
            }
            environment[entries++] = optarg;
            break;
        case 'n': count = atoi(optarg); break;
        case 'r': report = optarg; break;
        case 'T': gaps = optarg; break;
        case 'x': in_place = 1; break;
        case 'm': memory = 1; break;
        default: return 127;
        }
    }
    environment[entries] = NULL;
    if (optind >= argc) {
        fprintf(stderr, "launch: no program\n");
        return 127;
    }
    char **program = argv + optind;
    FILE *report_file = NULL;
    if (report) {
        report_file = fopen(report, "a");
        if (!report_file) die(report);
    }
    if (gid >= 0) {
        gid_t group = (gid_t)gid;
        if (setgroups(1, &group) != 0 || setgid(group) != 0) die("setgid");
    }
    if (uid >= 0 && setuid((uid_t)uid) != 0) die("setuid");
    if (in_place) {
        if (cpu >= 0) pin(cpu);
        redirect(in, 0, O_RDONLY);
        redirect(out, 1, O_WRONLY | O_CREAT | O_TRUNC);
        redirect(err, 2, O_WRONLY | O_CREAT | O_TRUNC);
        execve(program[0], program, environment);
        _exit(127);
    }
    if (gaps && reader_cpu >= 0) pin(reader_cpu);
    for (int run = 0; run < count; run++) {
        int line_pipe[2] = {-1, -1};
        if (gaps && pipe2(line_pipe, O_CLOEXEC) != 0) die("pipe");
        int64_t start = now_ns();
        pid_t child = fork();
        if (child < 0) die("fork");
        if (child == 0) {
            if (cpu >= 0) pin(cpu);
            redirect(in, 0, O_RDONLY);
            if (gaps) {
                if (dup2(line_pipe[1], 1) < 0) die("dup2");
            } else {
                redirect(out, 1, O_WRONLY | O_CREAT | O_TRUNC);
            }
            redirect(err, 2, O_WRONLY | O_CREAT | O_TRUNC);
            if (memory && ptrace(PTRACE_TRACEME, 0, 0, 0) != 0) _exit(127);
            execve(program[0], program, environment);
            _exit(127);
        }
        long anon = -1, file = -1;
        if (memory) at_its_exit(child, &anon, &file);
        if (gaps) {
            close(line_pipe[1]);
            if (fcntl(line_pipe[0], F_SETFL, O_NONBLOCK) != 0) die("fcntl");
            int copy = open(out ? out : "/dev/null", O_WRONLY | O_CREAT | O_TRUNC, 0644);
            if (copy < 0) die("the output file");
            size_t capacity = 1 << 20, lines = 0;
            int64_t *arrived = malloc(capacity * sizeof(int64_t));
            static char buffer[1 << 16];
            if (!arrived) die("malloc");
            for (;;) {
                ssize_t got = read(line_pipe[0], buffer, sizeof buffer);
                if (got == 0) break;
                if (got < 0) {
                    if (errno == EAGAIN || errno == EINTR) continue;
                    die("read");
                }
                int64_t at = now_ns();
                for (ssize_t i = 0; i < got; i++) {
                    if (buffer[i] != '\n') continue;
                    if (lines == capacity) {
                        capacity *= 2;
                        arrived = realloc(arrived, capacity * sizeof(int64_t));
                        if (!arrived) die("realloc");
                    }
                    arrived[lines++] = at;
                }
                if (write(copy, buffer, (size_t)got) != got) die("the output file");
            }
            close(copy);
            close(line_pipe[0]);
            FILE *gaps_file = fopen(gaps, "w");
            if (!gaps_file) die(gaps);
            for (size_t i = 0; i < lines; i++) {
                fprintf(gaps_file, "%lld\n", (long long)(arrived[i] - (i ? arrived[i - 1] : start)));
            }
            fclose(gaps_file);
            free(arrived);
        }
        int status = 0;
        struct rusage used;
        if (wait4(child, &status, 0, &used) < 0) die("wait4");
        int64_t wall = now_ns() - start;
        if (report_file) {
            fprintf(report_file, "%lld\t%lld\t%lld\t%ld\t%ld\t%ld\t%d", (long long)wall,
                    (long long)used.ru_utime.tv_sec * 1000000 + used.ru_utime.tv_usec,
                    (long long)used.ru_stime.tv_sec * 1000000 + used.ru_stime.tv_usec, used.ru_maxrss,
                    used.ru_minflt, used.ru_majflt,
                    WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status));
            if (memory) fprintf(report_file, "\t%ld\t%ld", anon, file);
            fputc('\n', report_file);
            fflush(report_file);
        }
    }
    return 0;
}
