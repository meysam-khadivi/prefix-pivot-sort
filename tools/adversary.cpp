// McIlroy "A Killer Adversary for Quicksort" (1999): comparisons / (n log2 n).
// Build: g++ -O2 -std=c++17 adversary.cpp -o adversary
#include <algorithm>
#include <cstdint>
#include <cstring>
#include <functional>
#include <type_traits>
#include <vector>
#include "../cpp/prefix_pivot_sort.hpp"
#include "../benchmark/cpp/pdqsort.h"
#include <cstdio>
#include <cmath>
#include <vector>
#include <random>
#include <algorithm>
#include <functional>
static std::vector<int> val; static int gas, nsolid, candidate; static long long ncmp;
struct Adv{ bool operator()(int x,int y)const{ ncmp++;
  if(val[x]==gas && val[y]==gas){ if(x==candidate) val[x]=nsolid++; else val[y]=nsolid++; }
  if(val[x]==gas) candidate=x; else if(val[y]==gas) candidate=y;
  return val[x]<val[y]; } };
template<class F> double antiqsort(long n,F sortf){
  val.assign(n,0); gas=n; nsolid=0; candidate=0; ncmp=0;
  for(long i=0;i<n;i++) val[i]=gas;
  std::vector<int> a(n); for(long i=0;i<n;i++)a[i]=i;
  sortf(a.data(),n,Adv());
  for(long i=1;i<n;i++) if(val[a[i]]<val[a[i-1]]){ printf("  NOT SORTED!\n"); break; }
  return (double)ncmp/(n*std::log2((double)n));
}
int main(){
  printf("McIlroy adversary: comparisons / (n log2 n)\n%10s %12s %12s %12s\n","n","Prefix Pivot Sort","pdqsort","std::sort");
  for(long n:{1000L,10000L,100000L,1000000L}){
    double a5=antiqsort(n,[](int*a,long n,Adv c){prefix_pivot::sort(a,a+n,c);});
    double pq=antiqsort(n,[](int*a,long n,Adv c){pdqsort(a,a+n,c);});
    double ss=antiqsort(n,[](int*a,long n,Adv c){std::sort(a,a+n,c);});
    printf("%10ld %12.2f %12.2f %12.2f\n",n,a5,pq,ss);
  }
}
