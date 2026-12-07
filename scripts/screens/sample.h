// Test data for scripts/compare-screens.sh. Do not edit: the screens change.
#if !defined(SAMPLE_H)
#define SAMPLE_H

struct Sample_Pair{
    int first;
    int second;
};

inline int
sample_sum(Sample_Pair pair){
    return(pair.first + pair.second);
}

#endif
